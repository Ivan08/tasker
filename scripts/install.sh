#!/bin/sh
# Only this small copy step needs elevated rights for a system prefix.
set -eu
action=$1
src=$2
prefix=${3%/}
stage=${4%/}
case "$3" in /*) ;; *) echo 'PREFIX must be absolute' >&2; exit 2 ;; esac
case "$stage" in ''|/*) ;; *) echo 'DESTDIR must be absolute' >&2; exit 2 ;; esac
if printf %s "$prefix" | LC_ALL=C grep -q '[[:cntrl:]]' || [ "$(printf %s "$prefix" | wc -l)" -ne 0 ]; then
    echo 'Control characters in PREFIX are unsupported' >&2
    exit 2
fi
id=org.tasker.Tasker
bin=$stage$prefix/bin/tasker
desktop=$stage$prefix/share/applications/$id.desktop
icon=$stage$prefix/share/icons/hicolor/scalable/apps/$id.svg
fail() { echo "$*" >&2; exit 1; }

# Never overwrite a hand-written launcher, an unrelated program or a symlink.
for path in "$bin" "$desktop" "$icon"; do
    if [ -L "$path" ] || { [ -e "$path" ] && [ ! -f "$path" ]; }; then
        fail "Not a regular file: $path"
    fi
done
if [ -e "$desktop" ] && ! grep -qxE 'X-Tasker-(Installed|Generated)=true' "$desktop"; then
    fail "Unmanaged desktop entry: $desktop"
fi
if [ -e "$icon" ] && ! cmp -s "assets/$id.svg" "$icon" &&
   ! grep -qsx 'X-Tasker-Installed=true' "$desktop"; then
    fail "Unmanaged icon: $icon"
fi
if [ -e "$bin" ] && ! grep -aqF 'Tasker for Linux x86-64' "$bin"; then
    fail "Unrelated executable: $bin"
fi
case "$action" in
    uninstall)
        if [ -e "$desktop" ] && grep -qx 'X-Tasker-Installed=true' "$desktop"; then
            rm -f -- "$desktop" "$icon" "$bin"
            echo "Removed $bin"
        else
            echo "No Tasker installation under $stage$prefix"
        fi
        exit 0 ;;
    install) ;;
    *) fail "Unknown action: $action" ;;
esac
if [ ! -f "$src" ] || [ ! -x "$src" ] || ! grep -aqF 'Tasker for Linux x86-64' "$src"; then
    fail "Missing Tasker binary: $src (run make package first)"
fi

work=$(mktemp -d)
tmp=
cleanup() {
    if [ -n "$tmp" ]; then rm -f -- "$tmp"; fi
    rm -rf -- "$work"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
# Escape the Desktop Entry string, then the quoted Exec argument. The
# staging directory must never appear in the installed launcher.
{
    sed '/^Exec=/d' "assets/$id.desktop"
    printf 'Exec="'
    printf '%s' "$prefix/bin/tasker" | sed 's/\\/\\\\\\\\/g; s/["$`]/\\\\&/g; s/%/%%/g'
    printf '" --portable\n'
} > "$work/launcher"

replace() {
    if cmp -s "$1" "$2" && [ "$(stat -c %a "$2")" = "$3" ]; then
        echo "Up to date: $2"
        return
    fi
    mkdir -p -- "${2%/*}"
    # Rename on the same filesystem so a running Tasker keeps its old inode.
    tmp=$(mktemp "$2.XXXXXXXX")
    install -m "$3" -- "$1" "$tmp"
    mv -fT -- "$tmp" "$2"
    tmp=
    echo "Installed $2"
}
replace "$src" "$bin" 755
replace "assets/$id.svg" "$icon" 644
replace "$work/launcher" "$desktop" 644
