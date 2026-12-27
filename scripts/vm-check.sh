#!/usr/bin/env bash
# Optional Linux integration tests. Only the guest gets a disposable NVMe
# controller and CAP_NET_ADMIN. No host disk or network interface is attached.
set -euo pipefail
binary=$1
tests=$2
kernel=${KERNEL:-/boot/vmlinuz-$(uname -r)}
if [[ ! -r $kernel ]]; then
    echo "Set KERNEL to a readable image matching the host modules ($(uname -r))" >&2
    exit 2
fi
busybox=$(command -v busybox)
segments=$(readelf -lW "$busybox")
if [[ $segments == *INTERP* ]]; then
    echo 'A static BusyBox is required in the initramfs' >&2
    exit 2
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
root=$tmp/root
mkdir -p "$root"/{bin,dev,proc,sys,tmp,run}
install -m 755 "$busybox" "$root/bin/busybox"
ln -s busybox "$root/bin/sh"
install -m 755 "$binary" "$root/tasker"
install -m 755 "$tests" "$root/tests"
for module in nvme tcp_diag udp_diag; do
    modprobe --show-depends "$module"
done | awk '$1 == "insmod" && !seen[$2]++ {print $2}' > "$tmp/deps"
: > "$root/modules"
while read -r module; do
    name=${module##*/}
    case "$module" in
        *.zst) zstdcat "$module" > "$root/${name%.zst}" ;;
        *.xz)  xzcat "$module" > "$root/${name%.xz}" ;;
        *.gz)  zcat "$module" > "$root/${name%.gz}" ;;
        *.ko)  cp "$module" "$root/$name" ;;
        *) echo "Unsupported module $module" >&2; exit 2 ;;
    esac
    echo "/${name%%.ko*}.ko" >> "$root/modules"
done < "$tmp/deps"
cat > "$root/init" <<'GUEST'
#!/bin/sh
set -e
export PATH=/bin
trap '/bin/busybox poweroff -f' EXIT
/bin/busybox mount -t proc none /proc
/bin/busybox --install -s /bin
mount -t sysfs none /sys
mount -t devtmpfs none /dev
while read -r module; do insmod "$module"; done < /modules
ip link set lo up
/tasker --version
/tasker --snapshot
/tests --test-threads=1
/tests --ignored --test-threads=1
echo 'TASKER_VM_PASSED'
GUEST
chmod 755 "$root/init"
(cd "$root" && find . -print0 | cpio --null -o --format=newc --owner=0:0 | gzip -1 > "$tmp/init.gz")
truncate -s 256M "$tmp/disk.img"
accel=(-accel tcg -cpu max)
if [[ -w /dev/kvm ]]; then accel=(-accel kvm -cpu host); fi
timeout 180s qemu-system-x86_64 "${accel[@]}" -smp 2 -m 640M -nodefaults -nic none \
    -display none -monitor none -serial stdio -no-reboot -kernel "$kernel" \
    -append 'console=ttyS0 quiet panic=-1' -initrd "$tmp/init.gz" \
    -drive "file=$tmp/disk.img,id=test,format=raw,if=none,snapshot=on" \
    -device nvme,drive=test,serial=TASKER-TEST-NVME | tee "$tmp/guest.log"
grep -q '^TASKER_VM_PASSED' "$tmp/guest.log"
