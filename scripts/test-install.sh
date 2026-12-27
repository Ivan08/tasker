#!/bin/sh
set -eu
binary=${1:?pass the path to tasker}
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
prefix='/opt/Tasker Demo 100%'
root=$stage$prefix
id=org.tasker.Tasker
bin=$root/bin/tasker
desktop=$root/share/applications/$id.desktop
icon=$root/share/icons/hicolor/scalable/apps/$id.svg
deploy() { sh scripts/install.sh "$1" "$binary" "$prefix" "$stage"; }

deploy install
cmp "$bin" "$binary"
cmp "$icon" "assets/$id.svg"
test "$(stat -c %a "$bin")" = 755
grep -qxF 'Exec="/opt/Tasker Demo 100%%/bin/tasker" --portable' "$desktop"
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$desktop"; fi
first=$(stat -c '%i %y' "$bin" "$desktop" "$icon")
deploy install
test "$first" = "$(stat -c '%i %y' "$bin" "$desktop" "$icon")"

# Simulate a different previous build and keep it open until the update ends.
echo previous >> "$bin"
old=$(stat -c %i "$bin")
exec 3< "$bin"
deploy install
test "$old" != "$(stat -c %i "$bin")"
test "$old" = "$(stat -Lc %i "/proc/$$/fd/3")"
exec 3<&-
cmp "$bin" "$binary"
"$bin" --version
deploy uninstall
test ! -e "$bin" && test ! -e "$icon" && test ! -e "$desktop" || exit 1
deploy uninstall

# Refuse to replace an unrelated file. A generated hidden entry can be upgraded.
echo custom > "$desktop"
if deploy install 2>/dev/null; then exit 1; fi
test "$(cat "$desktop")" = custom
test ! -e "$bin"
printf '[Desktop Entry]\nX-Tasker-Generated=true\nNoDisplay=true\n' > "$desktop"
deploy install
grep -qx 'X-Tasker-Installed=true' "$desktop"
deploy uninstall
ln -s "$binary" "$bin"
if deploy install 2>/dev/null; then exit 1; fi
test -L "$bin"
echo 'Install checks passed'
