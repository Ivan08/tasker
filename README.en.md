<p align="center"><img src="assets/org.tasker.Tasker.svg" width="72" alt="Tasker"></p>

# Tasker for Linux

[Русский](README.md) · **English** · [Español](README.es.md)

[![Linux CI](https://github.com/Ivan08/tasker/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Ivan08/tasker/actions/workflows/ci.yml) &nbsp; [Download Tasker 0.2.2](https://github.com/Ivan08/tasker/releases/download/v0.2.2/tasker) · [Releases](https://github.com/Ivan08/tasker/releases) · [Tests and benchmarks](docs/quality.en.md)

Find the process using your CPU or GPU, watch device usage change over time and see which program owns a port. Tasker ships as **one 4.11 MiB executable for Linux x86‑64**. It supports Wayland, X11 and a terminal snapshot. Version 0.2.2 has a Russian interface. Builds from main also support English.

![Overview with CPU, memory, GPU, disk and network charts](docs/overview.png)

## Quick start

Download [`tasker`](https://github.com/Ivan08/tasker/releases/download/v0.2.2/tasker), make it executable with `chmod +x tasker` and run `./tasker`. To download and verify the SHA‑256 checksum, run the following in an empty directory.

```sh
url=https://github.com/Ivan08/tasker/releases/download/v0.2.2
curl -fLO "$url/tasker" &&
curl -fLO "$url/SHA256SUMS" &&
sha256sum --check SHA256SUMS &&
chmod +x tasker &&
./tasker
```

Tasker tries Wayland first, then X11. For an SSH session or a machine without a display, run `./tasker --snapshot`. It takes two samples to calculate rates. Run `./tasker --portable` to avoid writing an icon and desktop entry to your profile.

The font, renderer, keyboard handling, display protocol clients and musl are built in. The target machine needs no Rust, GTK, Qt, Xlib or Wayland client library installation. Your desktop session provides the display server. Tasker reads `/proc`, `/sys`, netlink and the available driver interfaces. Monitoring needs no external commands. Tasker never requests elevated privileges.

## Processes · Процессы

Click a row to see current CPU, RSS, disk I/O, TCP traffic, GPU usage and GPU memory in the sidebar. **Double-click or press `Enter`** to open six charts for the past minute. Click “Сеть TCP” in the sidebar to see the selected process's connections.

![Process list with live FFmpeg metrics in the sidebar](docs/processes.png)

- Switch between a list, a process tree, groups by application or user, and a CPU or memory treemap.
- Sort, pin rows, choose columns and select multiple processes. Hovering temporarily holds the row order while values continue to update. You can change this in the “⋯” menu.
- Use the context menu to change nice values and CPU affinity, suspend or resume execution, or terminate a process or tree. Tasker asks for confirmation. Sending signals requires `pidfd_open` support and permission to control the target process.

<details>
<summary><strong>Process charts, threads, files and modules</strong></summary>

![FFmpeg encoding on the GPU and streaming over TCP](docs/process.png)

Tasker identifies a process by PID and start time. Recent table history has a 768 KiB budget. The dialog opens with the available samples. If the process exits, its last values remain visible until the dialog closes. Reusing the PID does not mix in data from another process.

While the dialog is open, Tasker samples the selected process at the configured interval. At a 1 s interval, the table behind the dialog refreshes about every 4 s and immediately when you close the dialog. `F5` requests a full sample. If the “Сеть TCP” column is enabled, the table refreshes on every sample.

Hover over a line to inspect a sample. `Ctrl+C` copies the readings. The General, Threads, Files and Modules tabs share one snapshot, loaded in the background when first needed. Press `F5` to refresh it.

Process CPU is a share of the total capacity of all logical CPUs. Memory is RSS, so shared pages may appear in several processes. Reads and writes come from `/proc/PID/io`. Down means read or receive, up means write or transmit. With the TCP column disabled, TCP collection starts when you select the process. Rates require two samples.

</details>

## Performance · Производительность

“Все графики” shows all devices in one grid. In a narrow window, look for the four-square button. Click a card for details. Search or scroll through logical CPUs and kernel time, RAM and swap, GPUs, disks, network interfaces and batteries.

Charts cover 60 seconds. At 500 ms, Tasker collects up to 120 samples a minute. The numbers update as each sample arrives. To keep the lines moving smoothly, Tasker displays the curves one sampling interval plus 100 ms behind real time. This also applies to the thumbnails and per-process charts. Gaps longer than six seconds stay visible.

A minimized window keeps device and selected process history without drawing, at intervals of at least one second. Pausing stops sampling.

![NVIDIA activity under consecutive NVENC and CUDA workloads](docs/gpu.png)

<details>
<summary><strong>CPU, GPU, sensors and SMART</strong></summary>

- In the per-core view, click P or E in the legend to filter hybrid CPU cores. Click again to clear. These labels appear when Linux exposes both lists. Sensors show available temperatures, frequencies and power. Physical [coretemp](https://docs.kernel.org/hwmon/coretemp.html) IDs may differ from logical CPU numbers.
- Each GPU has Overview, Sensors and Processes tabs. Available readings depend on the driver and may include utilization, VRAM, clocks, temperature, power, video encoding and decoding, fan speed and PCIe data. Click a GPU client to jump to its process.
- **NVIDIA**. Tasker reads [RUSD telemetry](https://github.com/NVIDIA/open-gpu-kernel-modules/blob/595.112.07/src/common/sdk/nvidia/inc/class/cl00de.h) without NVML or `nvidia-smi`. Pink shows the busiest available engine and blue shows the percentage of VRAM in use. NVENC can be busy while the graphics engine is idle. Tasker estimates per-process utilization from the latest batch of driver samples. The value can repeat when Tasker polls faster than the driver updates the batch. Unknown formats are skipped.
- **Intel and AMD**. Tasker uses sysfs, hwmon and [DRM statistics](https://docs.kernel.org/gpu/drm-usage-stats.html). On i915, “Вне RC6” measures time outside deep sleep. “Макс. по DRM” shows the busiest engine across visible clients. Shared buffers may count more than once. Integrated graphics can use system RAM.
- The process table shows the maximum available activity across engines and GPUs and sums GPU memory. Cards marked `suspended` are skipped. Hardware testing covered Intel Iris Xe and NVIDIA GeForce RTX 3080 Ti Laptop with driver 595.112.07. AMD coverage uses fixtures.
- NVMe SMART data is read on demand. The kernel may restrict controller access. Other disk metrics remain available independently.

</details>

## Connections · Подключения

Search by port number or use `port:443`. Click the folder button to show the **executable path**. Double-click a connection to jump to its owner. The table shows local TCP and UDP sockets over IPv4 and IPv6, PIDs, addresses, ports, states, queues and available TCP statistics. You can group by application, pin entries and copy fields from the context menu.

![Loopback TCP and UDP sockets with executable paths](docs/connections.png)

Tasker maps sockets to owners through accessible file descriptors. A new owner may appear after a delay. Shared sockets show the available owner paths. A dash means the metric is unavailable. Per-process TCP rates cover sockets with one visible owner and accessible counters. UDP traffic is excluded and short connections can fall between samples.

If netlink is restricted, Tasker falls back to `/proc/net` with fewer metrics. Closing an established TCP connection requires `SOCK_DESTROY` support and `CAP_NET_ADMIN`.

## Controls

| Action | Keys |
| --- | --- |
| Open a section or move between sections | `Ctrl+1`, `Ctrl+2`, `Ctrl+3`, `Ctrl+4`, `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| Search by name, PID, path or port | `Ctrl+F`, e.g. `pid:123` or `port:443`. Separate alternatives with `\|` |
| Pause or resume, refresh once | `Space`, `F5` |
| Select individual rows or a range | `Ctrl` or `Shift` with a click |
| Select all visible processes, copy selection | `Ctrl+A`, `Ctrl+C` |
| Open a process or jump to a socket owner | `Enter` |
| Request process termination or TCP disconnect | `Delete` |
| Move between process tabs | `←`, `→` |
| Zoom out, in or reset | `Ctrl+−`, `Ctrl++`, `Ctrl+0` |
| Help, close dialog or clear search, quit | `F1`, `Esc`, `Ctrl+Q` |

Click the logo, title or empty title bar space to maximize or restore the window. Drag to move it. Pins last for the current session.


### New in builds from main

Click the sliders next to **⋯** or select **⋯ → Settings**. Theme, color scheme, language and interval changes take effect immediately. The dialog stays open between changes. Click Done or press Esc to close it. On normal exit Tasker saves these choices, scale, interval, window size, process columns, path visibility and both sort orders in `$XDG_CONFIG_HOME/tasker/settings` (usually `~/.config/tasker/settings`). CLI flags take precedence. `--portable` skips loading and saving preferences.

Open **Services** (`Ctrl+4`). Click a tab or use the left and right arrows outside the search field.

**Find a failed service**

1. Choose **System services** or **User services** depending on which manager starts the service.
2. Select **All states → Failed**. To narrow the list, press `Ctrl+F` and enter part of a name, unit ID or executable path, such as `/usr/bin/`. Search ignores case.
3. Open **Errors** for the service. After a restart, press `F5`. If the service disappears from the filtered list, switch back to **All states** to check its new state.

Counts reflect the search text. The categories overlap because **Active** includes both **Running** (`active · running`) and **Active (exited)** (`active · exited`). Choose **Other states** to find services that are starting up (`activating`).

**Find a disabled startup program**. In **Startup**, select **Disabled** and search by name, ID or path. If you disabled the entry in Tasker, you can restore it for your next login.

Click the executable path to copy it. Tasker reads `Exec` for startup entries and `ExecStart` for services, omitting arguments. It may show an interpreter or launcher. If no path is available, it shows the program name or “—”.

- **Process search** supports `cpu:>50`, `ram:>1G`, `user:root` and `state:zombie`. Spaces combine conditions and `|` separates alternatives. CPU is a percentage of system capacity. RAM is RSS with binary K, M, G and T suffixes.
- **Startup** lists XDG autostart entries. Disable or restore an entry for your next login without editing system files.
- **System services and user services** list loaded systemd services. Type to filter, confirm start, stop or restart, and press F5 to refresh after dispatch. Errors shows up to 60 recent errors. These features use `/usr/bin/systemctl` and `/usr/bin/journalctl` with your current permissions.
- **Mini monitor** opens a separate CPU, RAM, GPU and network window. Press Esc to close. It prefers X11 or XWayland for always-on-top support. With `--mini --backend wayland`, use the desktop’s window rules.

```sh
./tasker --page services
./tasker --mini
./tasker --lang en --palette 1
./tasker --page performance --interval 500
./tasker --page connections --light --scale 1.25
./tasker --backend x11 --portable
./tasker --snapshot
./tasker --licenses
./tasker --help
```

The `--page` values are `processes`, `performance`, `connections` and `services`. Choose an interval of 500, 1000, 2000 or 5000 ms, a scale from 0.7 to 2.0 and a backend of `auto`, `wayland` or `x11`.

## Build, install and update

Building requires Rust 1.95 or later with Cargo, the musl target, GNU Make and standard Linux tools including binutils. [Cargo.lock](Cargo.lock) pins package versions. The [Cargo configuration](.cargo/config.toml) selects `rust-lld`.

```sh
git clone https://github.com/Ivan08/tasker.git
cd tasker
rustup target add x86_64-unknown-linux-musl
make
make install
```

| Command | Result |
| --- | --- |
| `make` or `make package` | Build, verify and package `dist/tasker` and `dist/SHA256SUMS` |
| `make build`, `make run`, `make snapshot` | Build a release, launch the GUI or print a snapshot |
| `make install` | Install or update under `~/.local` with a launcher and icon |
| `make install-bin` | Install an existing `dist/tasker` without compiling |
| `make uninstall` | Remove the installed program, launcher and icon |
| [`make codefactor`](CONTRIBUTING.md) | Check all Rust sources and tests locally |
| [`make hooks`](CONTRIBUTING.md) | Install the local Codefactor check for direct pushes to `main` |
| `make bench-gui` | Measure UI and sampler CPU separately as percentages of one core, plus RSS. Includes a second CPU run with a full chart and a process dialog test. Add `WESTON=1` to include Wayland |
| `make clean` | Remove build outputs, local reports and package files. The installed copy stays in place |
| `make help` | List all targets, including tests, coverage and benchmarks |

After updating the source, run `make install` again. Cargo rebuilds changed inputs. Identical files retain their timestamps. The new executable replaces the old one atomically and takes effect on the next launch. If `~/.local/bin` is outside your `PATH`, run `~/.local/bin/tasker` or open Tasker from the applications menu.

For all users, run `make install PREFIX=/usr/local SUDO=sudo`. Only the file installation step needs elevated privileges. Use `make uninstall PREFIX=/usr/local SUDO=sudo` to remove it. To stage a package, use `make install PREFIX=/usr DESTDIR="$PWD/stage"`.

<details>
<summary>Where the portable version stores its icon</summary>

On X11 the window provides five icon sizes. On Wayland, Tasker uses [xdg-toplevel-icon-v1](https://wayland.app/protocols/xdg-toplevel-icon-v1). On GNOME and Wayland desktops without this protocol, a normal launch can create the hidden entry `applications/org.tasker.Tasker.desktop` and icon `icons/hicolor/scalable/apps/org.tasker.Tasker.svg` under `$XDG_DATA_HOME` or `~/.local/share`. Existing custom files are preserved. GNOME may take a moment to refresh the icon. Pass `--portable` to skip writing both files.

</details>

## Release checks

For **0.2.2**, 70 standard tests and 2 additional tests in QEMU passed. The local run reached **85.49% line coverage**. The [quality report](docs/quality.en.md) includes methods, size, SHA‑256, CPU and RSS readings, stability results and limitations. [GitHub Actions](https://github.com/Ivan08/tasker/actions) provides HTML and LCOV reports for tested changes.

[Report a bug or suggest a change](CONTRIBUTING.md) · [Report a vulnerability](SECURITY.md)
