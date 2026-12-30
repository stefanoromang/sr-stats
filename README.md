# SR Stats

A system monitor for the Mac menu bar, written in Rust. See your CPU, GPU, memory, disk, network, battery, temperatures and fans at a glance, and click any figure for the details.

SR Stats was inspired by [Stats](https://github.com/exelban/stats) and rebuilt from scratch to be lighter. On an Apple M5 Max running macOS 27.4, measured side by side:

| | SR Stats | Stats 3.1.4 |
|---|---|---|
| Memory (physical footprint) | 15–25 MB | 75 MB |
| CPU, at a 2-second update | about 0.2% | 3–15% |
| Launch to figures in the menu bar | about 145 ms | |
| App size | under 1 MB | |

<p align="center"><img src="docs/screenshots/sr-menubar.png" width="302" alt="The SR Stats strip in the menu bar: CPU, GPU, RAM, SSD, network, battery and CPU temperature"></p>

<p align="center">
  <img src="docs/screenshots/sr-cpu.png" width="240" alt="CPU panel: total use, graph, every core grouped by type, busiest apps">
  <img src="docs/screenshots/sr-ram.png" width="240" alt="Memory panel: memory in use, graph, breakdown, apps using the most">
  <img src="docs/screenshots/sr-net.png" width="240" alt="Network panel: speeds, graph, addresses with copy buttons">
</p>

<p align="center">
  <img src="docs/screenshots/sr-disk.png" width="240" alt="Disk panel: space used, read and write graph, apps using the disk">
  <img src="docs/screenshots/sr-sensors.png" width="240" alt="Sensors panel: CPU and GPU temperature, fans, system power">
  <img src="docs/screenshots/sr-bat.png" width="240" alt="Battery panel: charge, power, health, cycles">
</p>

<p align="center"><sub>SR colors. The same panels in Dark and Light are in <a href="docs/screenshots">docs/screenshots</a>. Addresses and app names are examples.</sub></p>

<p align="center">
  <img src="docs/screenshots/dark-cpu.png" width="240" alt="CPU panel in the Dark theme">
  <img src="docs/screenshots/light-cpu.png" width="240" alt="CPU panel in the Light theme">
</p>

## What it shows

One strip of small figures in the menu bar. Click a figure for its panel; click it again, press Escape or click anywhere else to close it.

- **CPU:** total use, user and system, each core grouped by core type, load average, uptime, and the busiest apps.
- **GPU:** use, renderer and tiler, memory in use, temperature.
- **Memory:** memory in use (as Activity Monitor counts it), app, wired, compressed, cached files, swap, memory pressure, and the apps using the most.
- **Disk:** space used on the startup disk, read and write speed, every other drive you have connected, and the apps reading and writing right now.
- **Network:** download and upload speed, interface, local and IPv6 addresses, router, DNS, your external IP, and data received and sent. Click an address to copy it.
- **Battery:** charge, time to full or empty, power in or out, adapter, health, cycle count, temperature.
- **Sensors:** CPU and GPU temperature, fan speeds, total system power.
- **Bluetooth:** battery of connected keyboards, mice and trackpads.
- **Clock:** the time in the cities you choose.

Every panel has a 4-minute graph.

## Settings

Right-click the strip, or press **Settings** in any panel:

- Choose which figures show. Battery, Bluetooth and Clock start hidden.
- Update every 1, 2 or 5 seconds.
- Pick the clock cities.
- Turn **alerts** on or off. With alerts on, macOS notifies you when the CPU stays above 90% for a minute, memory passes 90%, the startup disk is 95% full, the battery drops to 10% while unplugged, or the CPU passes 100 °C.
- Choose the colors: **Dark**, **Light** or **SR colors** (neon red and yellow on black). All three meet WCAG contrast.

On a Mac with a notch, if the strip is wider than the room left beside it, the last figures step aside, marked in the settings menu, instead of macOS hiding the whole strip.

## Install

You need macOS 13 or later and [Rust](https://rustup.rs).

```sh
git clone https://github.com/stefanoromang/sr-stats.git
cd sr-stats
./build.sh      # runs the tests, builds and signs build.noindex/SR Stats.app
./install.sh    # copies it to /Applications, adds it to your login items and opens it
```

The app is signed for your own Mac only (ad hoc), not notarized, so it is meant to be built from source. To remove it: quit SR Stats from its settings menu, delete `/Applications/SR Stats.app`, and remove it from **System Settings → General → Login Items**.

## Privacy

SR Stats has no account, no analytics and no update check. It reads everything from your Mac. The only time it uses the internet is to look up your external IP address, and only while the Network panel is open, at most once every 5 minutes, from `api.ipify.org` (falling back to `icanhazip.com`). It never asks for Location access, so it does not show the Wi-Fi network name. Fans are shown, not controlled: SR Stats never writes to your Mac's hardware.

## Why it is light

- **One menu-bar item for every figure.** Each extra status item costs macOS about 2 MB.
- **No view draws itself.** On macOS 27, a view that overrides `drawRect:` made AppKit reserve about 185 MB of graphics memory per window. SR Stats draws its panels into a small bitmap instead.
- **One memory cache, not one per CPU core.** `MallocSpaceEfficient`, set in `Info.plist`, saves about 13 MB on an 18-core chip.
- **It reads only what is on screen.** App lists only while a panel needs them, sensors every 10 seconds, Bluetooth every 30.

## For developers

- `core/` reads the figures, with no user interface: Mach for CPU and memory, IOKit for disk, GPU, battery and Bluetooth, one `sysctl` for all network interfaces, SystemConfiguration for router and DNS, the SMC (read-only) for temperatures, fans and power, and `libproc` for apps.
- `src/` is the app, built on AppKit through [objc2](https://github.com/madsmtm/objc2).
- `sr-stats --selftest` prints one reading of every figure. `sr-stats --bench` times each reader.
- `sr-stats --screenshots docs/screenshots` renders the strip and every panel in every theme from live readings, straight to PNG.
- `tools/clicktest.sh` checks how panels open and close; `tools/uitest.sh` opens every panel in every color theme and saves screenshots to `shots/`. Both post mouse clicks, so the terminal needs Accessibility permission.
- `SPEC.md` describes what SR Stats does and the limits it must stay within.

## Author

**Stefano Roman Gunness** conceived, designed and built SR Stats.

## License

[MIT](LICENSE) © 2026 Stefano Roman Gunness. Fonts, libraries and credits: [NOTICE.md](NOTICE.md).
