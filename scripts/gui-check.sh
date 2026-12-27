#!/bin/sh
# Run only under a private Xvfb. No clicks or keystrokes go to the host session.
set -eu
export LC_ALL=C
binary=${1:?pass the path to tasker}
cycles=${2:-1}
delay=${3:-0.4}
interval=500
label=cycle
case "$cycles" in
    bench) interval=1000; label=page ;;
    ''|*[!0-9]*|0) echo "Expected a positive cycle count" >&2; exit 2 ;;
esac
if [ "${4:-}" != --isolated ]; then
    for cmd in Xvfb xvfb-run xauth xdotool timeout; do
        command -v "$cmd" >/dev/null || { echo "Missing GUI test tool: $cmd" >&2; exit 2; }
    done
    exec xvfb-run -a -s "-screen 0 1650x1050x24 -nolisten tcp ${XVFB_EXTRA:-}" \
        sh "$0" "$binary" "$cycles" "$delay" --isolated
fi
unset WAYLAND_DISPLAY WAYLAND_SOCKET
backend=${BACKEND:-x11}
runtime=
compositor=
pid=
reap() {
    if [ -n "$1" ]; then
        kill "$1" 2>/dev/null || :
        wait "$1" 2>/dev/null || :
    fi
}
cleanup() {
    reap "$pid"
    reap "$compositor"
    if [ -n "$runtime" ]; then rm -rf "$runtime"; fi
}
trap 'cleanup' EXIT
trap 'exit 1' INT TERM
if [ "$backend" = wayland ]; then
    # Nest the Wayland compositor in the private X server so xdotool can
    # exercise native Wayland input without touching the actual desktop.
    runtime=$(mktemp -d)
    export XDG_RUNTIME_DIR="$runtime"
    weston --backend=x11-backend.so --shell=kiosk-shell.so --use-pixman \
        --no-config --idle-time=0 --width=1360 --height=850 --socket=tasker-test \
        > "$runtime/weston.log" 2>&1 &
    compositor=$!
    for _ in $(seq 1 150); do
        if [ -S "$runtime/tasker-test" ] || ! kill -0 "$compositor" 2>/dev/null; then break; fi
        sleep 0.1
    done
    [ -S "$runtime/tasker-test" ] || { cat "$runtime/weston.log" >&2; exit 1; }
    export WAYLAND_DISPLAY=tasker-test
fi
"$binary" --portable --backend "$backend" --interval "$interval" &
pid=$!
if [ "$backend" = wayland ]; then
    w=$(xwininfo -root -tree | awk '/Weston Compositor/ {print $1;exit}')
    test -n "$w"
else
    w=$(timeout 15s xdotool search --sync --onlyvisible --pid "$pid")
    xdotool getwindowname "$w" | grep -q Tasker
fi
xdotool windowfocus --sync "$w" mousemove 0 0
get_ticks() { awk '{print $14 + $15}' "/proc/$pid/stat"; }
thread_seconds() {
    # Prefer nanosecond CPU times. Fall back to ticks on kernels without
    # schedstat. Read all threads to keep the total and its parts in sync.
    awk -v pid="$pid" -v hz="$hz" '{
        path=FILENAME
        sub(/stat$/, "schedstat", path)
        used=($14+$15)/hz
        if ((getline line < path) > 0 && line+0 > 0) used=(line+0)/1e9
        close(path)
        total+=used
        if ($1 == pid) ui+=used
        if ($2 == "(tasker-sample)") sampler+=used
    } END {printf "%.9f %.9f %.9f\n", total, ui, sampler}' /proc/"$pid"/task/*/stat
}
get_time() { cut -d' ' -f1 /proc/uptime; }
key() { xdotool key --delay 55 "$@"; }
click() { xdotool mousemove --window "$w" "$1" "$2" click 1 mousemove 0 0; }
pause() { sleep "$delay"; kill -0 "$pid"; }
hz=$(getconf CLK_TCK)
t0=$(get_time)
start=$(get_ticks)
printf '%s,elapsed_s,cpu_pct,rss_kib,fds' "$label"
if [ "$cycles" = bench ]; then printf ',ui_pct,sampler_pct'; fi
printf '\n'
sample() {
    elapsed=$(get_time)
    ticks=$(get_ticks)
    if [ "$cycles" = bench ]; then end_threads=$(thread_seconds); fi
    rss=$(awk '/^Rss:/ {print $2}' "/proc/$pid/smaps_rollup")
    set -- /proc/"$pid"/fd/*
    awk -v n="$i" -v dt="$elapsed" -v t="$t0" -v a="$start" -v b="$ticks" -v hz="$hz" \
        -v rss="$rss" -v fd="$#" -v before="${begin_threads:-}" -v after="${end_threads:-}" 'BEGIN {
          dt -= t
          pct = dt > 0 ? 100/dt : 0
          total = (b-a)/hz
          if (before != "") {
              split(before, first)
              split(after, last)
              total = last[1]-first[1]
          }
          printf "%s,%.2f,%.2f,%d,%d", n, dt, total*pct, rss, fd
          if (before != "") printf ",%.2f,%.2f", (last[2]-first[2])*pct, (last[3]-first[3])*pct
          printf "\n"
        }'
}
benchmark_page() {
    i=$1
    sleep 3
    t0=$(get_time)
    start=$(get_ticks)
    begin_threads=$(thread_seconds)
    pause
    sample
}
if [ "$cycles" = bench ]; then
    benchmark_page processes
    key ctrl+2
    benchmark_page cpu
    click 1270 78
    benchmark_page overview
    # With the default duration, the second CPU run has a full minute
    # of curves. A fresh plot alone understates the cost of scrolling.
    click 1270 78
    benchmark_page cpu-repeat
    key ctrl+1 ctrl+f
    xdotool type --delay 40 "$pid"
    key Return
    sleep 1
    key Return
    benchmark_page inspector
    key Escape Escape ctrl+3
    benchmark_page connections
    key space
    benchmark_page paused
    cycles=0
    i=0
else
    i=0
    pause
    sample
fi
while [ "$i" -lt "$cycles" ]; do
    i=$((i + 1))
    key ctrl+1 ctrl+f
    xdotool type --delay 40 "$pid"
    key Return
    pause
    key Return
    pause
    key Right Right Right Right
    pause
    key Escape Escape F1
    pause
    key Escape ctrl+2
    pause
    click 1270 78
    pause
    if [ "$backend" = x11 ]; then
        xdotool windowsize --sync "$w" 760 510
        pause
        xdotool windowsize --sync "$w" 1360 850
    fi
    click 1270 78
    key ctrl+3
    pause
    click 1327 78
    key space F5
    pause
    key space
    if [ "$backend" = x11 ]; then
        xdotool windowunmap --sync "$w"
        pause
        xdotool windowmap --sync "$w" windowfocus --sync "$w"
    fi
    key ctrl+1
    pause
    sample
done
key ctrl+q
for _ in $(seq 1 100); do
    if ! kill -0 "$pid" 2>/dev/null; then
        wait "$pid"
        pid=
        cleanup
        trap - EXIT
        exit 0
    fi
    sleep 0.1
done
echo 'Window failed to close after Ctrl+Q' >&2
exit 1
