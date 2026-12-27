# Tasker 0.2.2 · release checks

[Project](../README.en.md) · [Русский](quality.md) · **English** · [Español](quality.es.md)

On December 27, 2026, **72 distinct tests** passed on Linux x86‑64. The standard suite covered 70 tests. Two additional tests ran in an isolated virtual machine. Local checks also covered installation, live updates, portability, display backends and repeated desktop interaction at a 500 ms interval.

[Test log](reports/tests.txt) · [Coverage by file](reports/coverage.txt) · [60 cycles](reports/stability.csv) · [X11](reports/bench-x11.csv) · [Wayland](reports/bench-wayland.csv) · [Sampling cost](reports/sampling.txt)

## Build

| Item | Result |
| --- | --- |
| Executable | [tasker](https://github.com/Ivan08/tasker/releases/download/v0.2.2/tasker), 4,305,736 bytes, 4.11 MiB |
| Format | ELF64 x86‑64, static PIE, no `INTERP` or `NEEDED` |
| Toolchain | Rust 1.99.1, LLVM 23.1.1, `x86_64-unknown-linux-musl`, `rust-lld` |
| Profile | Release, thin LTO, one codegen unit, symbols stripped |
| Host | Ubuntu 26.04.1, Linux 7.0.0-56-generic, Core i9‑12900H, 20 logical CPUs, 62.5 GiB RAM |

The published file has the following SHA‑256 checksum.

```text
39d12a046f81b080eee061c727eafebf096e9ccc98b0c7f3e9d91e75ead5e993  tasker
```

Download [SHA256SUMS](https://github.com/Ivan08/tasker/releases/download/v0.2.2/SHA256SUMS) into the same directory and run `sha256sum --check SHA256SUMS`. Different compilers, flags and build environments can change the output.

## Tests and coverage

| Suite | Passed | Scope |
| --- | ---: | --- |
| Library | 33 | Linux data collection, CPU, GPU, sockets, history, filtering, grouping and sorting |
| Application | 31 | Pixel rendering, buffers, scrolling, clicks, menus, confirmation, PID reuse and device changes |
| CLI | 2 | Version, help, licenses, headless snapshot, invalid arguments and missing display |
| Linux | 4 | Owned child process, loopback TCP and UDP sockets, targeted sampling and owner paths |
| QEMU only | 2 | Closing the selected test connection over IPv4 and IPv6 and reading SMART from a disposable NVMe device |

The standard suite passed in both debug and release profiles. QEMU repeated the four Linux tests and ran two more. The guest had two virtual CPUs, 640 MiB of RAM, a 256 MiB temporary disk image and loopback networking only. It had no access to host disks or network interfaces. `cargo fmt` and Clippy with `-D warnings` passed.

**Line coverage reached 85.49%**, with 11,092 of 12,975 instrumented lines and 915 of 1,051 functions executed. LLVM region coverage was 85.62%. Branch coverage was not measured.

| Code | Line coverage |
| --- | ---: |
| Linux collection and actions | 90.69% |
| Interface, events and charts | 87.24% |
| History and view models | 84.23% |
| Entry point, update loop and worker | 79.56% |
| Display backends and icon | 67.79% |

The local `cargo-llvm-cov 0.8.5` run combined library and binary tests, integration tests, CLI child processes and three graphical sessions. Separate test files and directories were excluded. LLVM's normal rules apply to inline test modules. QEMU runs do not contribute to these percentages. CI coverage can vary with hardware, permissions and timing.

## Stability and installation

The Xvfb run completed **60 cycles in 1,125.78 s** with a 500 ms interval. The script searched for Tasker by PID, opened process details and help, switched tabs, toggled the chart grid, paths and pause, resized the window, hid it and restored it. Tasker exited normally via `Ctrl+Q`. No crashes were observed during the run.

RSS at cycle boundaries peaked at 11.96 MiB and ended at 11.58 MiB. File descriptors ranged from 870 to 941, including the bounded process statistics file cache. Continuous interaction used an average of 18.00% of one logical CPU. The long run preceded the final compiler path remapping in 0.2.2. The graphical checks and per-page measurements were repeated with the final binary. This test cannot rule out rare failures or slow leaks.

Additional checks covered X11 with and without MIT-SHM, Wayland in Weston 14.0.2 and `--snapshot` in a minimal guest. Updating a running 0.2.1 to 0.2.2 left the old window on its original executable. Reinstallation preserved unchanged files and timestamps. Tests covered `DESTDIR`, spaces and percent signs in paths, desktop entries, symlink protection, repeated removal and cleanup in a separate directory.

## CPU and memory

Measurements used a 1360×850 window, a 1 s interval, a 3 s warm-up and about 30 s per page. X11 used Xvfb and Wayland used Weston inside Xvfb. CPU usage includes Tasker only. It is the change in total process ticks from `/proc/PID/stat` divided by `CLK_TCK` and elapsed time. 100% is one logical CPU. RSS was read from `smaps_rollup` at the end of each interval and includes mapped window buffers. A value of 0.00% means no measurable increase at the counter's resolution.

| Page | X11 CPU | X11 RSS, MiB | Wayland CPU | Wayland RSS, MiB |
| --- | ---: | ---: | ---: | ---: |
| Processes | 4.26% | 10.42 | 4.40% | 14.91 |
| Performance, CPU | 2.23% | 10.81 | 2.23% | 15.27 |
| All charts | 3.83% | 10.66 | 4.13% | 15.14 |
| Connections | 8.16% | 10.23 | 7.56% | 14.71 |
| Paused | 0.00% | 10.12 | 0.00% | 14.61 |

The laptop was throttling during the measurements. Spot readings were around 0.3–0.5 GHz with temperatures up to 96 °C. These results describe that run. Compare versions under matching power, temperature and process-count conditions.

`make bench` measures data collection without drawing. With 596 processes the median of 15 warm samples was 17.64 ms for the process list without GPU data, 21.81 ms with GPU data and 21.27 ms for connections. The [raw log](reports/sampling.txt) lists the cold sample separately.

<details>
<summary>Earlier measurements and chart continuity</summary>

On the same laptop, 0.2.1 at a 1 s interval with a Python PID filter used 0.85% of one CPU and 9.66 MiB on X11, 0.87% and 15.64 MiB on Wayland for the [sidebar](process-values.png) over 12 s. The [process dialog](process.png) used 1.03% and 10.21 MiB on X11, 1.05% and 16.29 MiB on Wayland over 14 s. With FFmpeg encoding on the GPU and streaming over local TCP at a 500 ms interval, X11 readings were 1.62% and 10.21 MiB over 16 s and 2.18% and 11.77 MiB over 48 s respectively.

The 0.1.0 → 0.2.0 comparison used about 580 processes, a 1 s interval, 2.2 s of warm-up and 26 s per page. Tasker thread times came from `schedstat`. The X11 window was 1360×850, the Wayland window 1440×940.

| Page | X11 CPU | X11 RSS, MiB | Wayland CPU | Wayland RSS, MiB |
| --- | ---: | ---: | ---: | ---: |
| Processes with GPU | 1.19 → 0.84% | 9.10 → 9.93 | 1.19 → 0.91% | 15.16 → 16.02 |
| CPU | 0.50 → 0.38% | 9.11 → 10.02 | 0.49 → 0.49% | 15.19 → 16.13 |
| NVIDIA | 1.18 → 0.33% | 9.36 → 9.83 | 1.18 → 0.38% | 15.36 → 15.85 |
| Connections | 2.05 → 1.05% | 9.43 → 9.99 | 2.21 → 1.25% | 15.46 → 15.99 |

For 16 sensor charts at a 500 ms interval, CPU use over 25 s dropped from 2.04% to 0.96% and RSS rose from 9.15 to 10.99 MiB. Minimized 0.2.0 kept history at 0.18% of one CPU. Version 0.1.0 stopped sampling at 0.01%. Hiding the window for 25 s left an 88-pixel gap in each [0.1.0 chart](sensors-before.png). All lines remained continuous in [0.2.0](sensors.png).

</details>

## Reproducing the checks

```sh
rustup component add rustfmt clippy llvm-tools-preview
cargo install cargo-llvm-cov --version 0.8.5 --locked
make check
make test-release
make package test-install
make smoke WESTON=1
make coverage WESTON=1
make stability CYCLES=60 DELAY=1.5
make bench-gui WESTON=1 DURATION=30
make bench
```

- GUI tests need Xvfb, `xvfb-run`, `xauth`, `xdotool`, `xwininfo` and GNU coreutils on the development machine. `WESTON=1` adds Weston with the X11 backend and kiosk shell. Use `make coverage GUI=0` without display tools. It will cover fewer lines.
- Find local reports in `target/reports/`. Open `html/index.html` for coverage. [CI](https://github.com/Ivan08/tasker/actions/workflows/ci.yml) retains the short stability run, HTML, LCOV and build artifacts for 14 days.
- `make test-vm KERNEL=/path/to/vmlinuz` requires QEMU x86‑64, static BusyBox, jq, cpio, gzip, kmod, module decompressors and a readable kernel image matching the host modules. The [script](../scripts/vm-check.sh) creates the guest and removes its temporary disk. Tests marked `--ignored` are for this guest.

## Limits

Hardware tests covered Intel Iris Xe and NVIDIA GeForce RTX 3080 Ti Laptop with driver 595.112.07. AMD tests use sysfs and DRM fixtures. Available metrics depend on kernel support, permissions and drivers. This release has no ARM build.

`cargo-audit 0.23.0` found no vulnerability advisories matching the versions in `Cargo.lock` in the [December 27 RustSec snapshot](https://github.com/RustSec/advisory-db/commit/3efcfee55d810116c8a14adfd04077b56cf006b0). One informational warning, [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html), concerns unmaintained `ttf-parser 0.25.1`. It is used indirectly to read the embedded font. Dependency audits cover published advisories only.
