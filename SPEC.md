# SR Stats: what to build

A menu-bar system monitor for macOS in Rust, inspired by Stats (github.com/exelban/stats). Goal: the same modules as Stats, with less memory, less CPU and a faster start, in a futuristic look (corner brackets, thin rules, neon figures). Original code only: Stats is a feature list and a benchmark, never a source to copy.

## Stack
- Rust 2024, `~/.cargo/bin/cargo`. Workspace: `core/` (metric readers, no UI, libc + raw FFI to Mach, sysctl, IOKit, CoreFoundation, SystemConfiguration, libproc) and the app crate in `src/` (AppKit through `objc2`, `objc2-foundation`, `objc2-app-kit`, `block2`).
- No Electron, no WebView, no Swift. `LSUIElement` app (no Dock icon). Built by `build.sh` into `build.noindex/SR Stats.app`, ad-hoc signed. Fonts registered with `ATSApplicationFontsPath` in Info.plist (folder `Fonts/` in Resources).

## Modules (one chip each in a single menu-bar strip; each opens its own popup)
1. **CPU:** total %, user/system split, per-core bars grouped by core type (for example 6 Super and 12 Performance cores on an M5 Max), load average, uptime, history graph, top 5 processes by CPU.
2. **GPU:** utilization %, renderer and tiler %, GPU memory in use, name and core count, history graph.
3. **RAM:** memory used (Activity Monitor definition: app + wired + compressed), never the total; app, wired, compressed, cached; pressure as Normal / Warning / Critical; swap used; history graph; top 5 processes by memory.
4. **Disk:** used and total of the boot volume, % full (as Finder reports it), read and write speed with history, every other browsable drive, and the apps reading and writing now.
5. **Network:** download and upload speed with history, interface and kind, local IPv4/IPv6, router, DNS, external IP (see Privacy), data received and sent since start.
6. **Battery:** level, charging state, time left, cycle count, health, temperature, power in or out, adapter watts.
7. **Sensors:** CPU and GPU temperature, fan speeds, system power, read from the SMC.
8. **Bluetooth:** battery level of connected devices that report it.
9. **Clock:** the time in up to 8 cities chosen from a list.

All modules share one status item (each extra item costs AppKit its own window, about 2 MB): a strip of small plates, a label over a figure, in the chosen theme's colors, each with a fixed width so the strip does not jump as figures change. Right-click the strip (or press Settings in a popup): show or hide each module, update interval (1, 2, 5 s), clock cities, alerts on or off, colors (Dark, Light, SR colors), How to use, Activity Monitor, Quit. Choices persist in user defaults. On a notched screen, when the strip is wider than the room beside the notch, the last chips step aside (marked in the settings menu) instead of macOS hiding the whole strip.

**Alerts** (on by default, as macOS notifications): CPU above 90% for a minute, memory above 90%, startup disk 95% full, battery at 10% unplugged, CPU above 100 °C. Each fires once when its condition has held long enough and again only after it has cleared.

**Accessibility:** VoiceOver reads every figure from the strip and opens the first panel on press; each panel exposes its lines as text in reading order.

## Popups
Borderless panel under the clicked item, one open at a time, closes on outside click or Escape. Three color themes, chosen in the settings menu: Dark and Light (neutral grays with one blue) and SR colors (background `#000000`, cards `#0a0b10`, text `#f2f5ff`, labels red `#ff5c5c`, accents and frames `#ff1a1a`, figures yellow `#fff200`). Every text color meets 4.5:1 contrast and every frame 3:1, checked by a test. Corner brackets and thin rules. Orbitron for headings and big figures, Exo 2 for text, IBM Plex Mono for labels. Graphs: thin yellow line over a faint red grid. Motion only when values change; none with Reduce Motion.

## Budget (measured against Stats 3.1.4 on an M5 Max, macOS 27.4: 75 MB footprint, 3 to 15% CPU)
- Physical footprint (`footprint -p PID`) under 20 MB after 10 minutes, with popups opened and closed.
- Average CPU under 0.3% with every popup closed, at the 2 s interval.
- Cold start to first menu-bar figures under 150 ms.
- No allocation that grows per sample; ring buffers sized once; process list only while a CPU or RAM popup is open; Sensors and Bluetooth read on a slow timer (10 s and 30 s), never on the fast one.

## Privacy and safety
- No telemetry, no update check, no account. The only outside request is the external IP: plain HTTPS to `https://api.ipify.org` (fallback `https://icanhazip.com`), only while the Network popup is open, at most every 5 minutes, 5 s timeout, reply validated as an IP before it is shown, marked in small text as an outside lookup.
- No Wi-Fi name (needs Location permission). No fan control (writes to the SMC, needs root): fans are read-only. No privileged helper, no administrator prompt.
- No process killing from the app.

## Proof
- `SR Stats.app/Contents/MacOS/sr-stats --selftest` prints one sample of every metric and exits; compare with `top`, `vm_stat`, `df`, `netstat -ib`, `route -n get default`, `scutil --dns`, `pmset -g batt`, `ioreg`.
- `--bench` prints the time per sample of every module.
- `cargo test` covers the parsers and the ring buffer.
- `SRSTATS_STARTUP=1` prints the time from process start to the first figures in the menu bar.
- `tools/clicktest.sh` checks opening and closing panels (56 steps); `tools/uitest.sh` screenshots every panel in every theme into `shots/` and prints the memory used.
