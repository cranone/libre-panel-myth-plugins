# Myth display and touch plugins for Libre Panel

English · [简体中文](README.zh-CN.md)

Use Libre Panel to drive Myth USB displays on Windows x64 with the existing libusb0 driver. You can build and install the plugin independently without recompiling Libre Panel. The plugin has been tested with plugin API 1 in the portable edition of Libre Panel 0.9.9.

| Display | Libre Panel driver | Theme canvas | Panel model setting | Default frame rate limit |
| --- | --- | --- | --- | --- |
| MCVKA08 (small) | `myth.a08` | 320 × 240 | `auto` | 15 FPS |
| MCVKC03 (wide) | `myth.c03` | 960 × 360 | `valkyrie-vk03-6.2` | 30 FPS |

You can connect either display on its own or use both together. The plugin supports one display per model and provides software brightness control. The wide display supports four touch widgets. Sensor collection and Myth.Cool skin import are outside the scope of this plugin.

## Requirements

- The USB hardware ID must be `VID_345F&PID_9132`, with libusb0 bound to the video interface `MI_03`. Keep the existing drivers for all other interfaces, including HID.
- Windows must be able to load the 64-bit `libusb0.dll` from `System32`. This repository does not include system drivers. On a new PC, install the matching driver from the device manufacturer first.
- Quit Myth.Cool from the system tray and make sure its launcher has also exited. Run Libre Panel as a standard user. Only one application should control the displays at a time.

## GitHub Releases

- `myth-libusb0.zip` provides both display drivers and works on its own.
- `myth-touch.zip` provides four designer widgets. Input requires the display plugin in the same host and a connected C03.
- `myth-bundle.zip` includes both. Move the old combined plugin out of plugins before upgrading to prevent duplicate registrations. Keep frame rates in the display settings and move the `["myth.c03"]` option `touch` to [touch settings](plugins/myth-touch/settings.toml). It defaults to true. Existing themes keep their widget IDs.

[bridge.py](plugins/myth-touch/myth_touch/bridge.py) looks up the v1 display context lazily through the host's internal registry. Either plugin can load first. Widgets render without a connection and retry binding at most once a second.

Download `myth-bundle.zip` from [Releases](https://github.com/cranone/libre-panel-myth-plugins/releases). The accompanying `.sha256` file contains its checksum. GitHub's automatic source archives do not include the DLL.

Maintainers can open **Actions → Package and release → Run workflow** to test a build without publishing. Download the workflow artifact and extract it once to get the plugin ZIP and checksum.

To publish, commit the desired version in [native/Cargo.toml](native/Cargo.toml) and its updated lockfile. Push the commit and a matching stable tag. For example, for version 0.4.0 run the following commands on `main`.

```powershell
git push origin main
git tag v0.4.0
git push origin v0.4.0
```

The [workflow](.github/workflows/release.yml) runs Rust and simulated display tests on Windows, verifies the release DLL, and publishes the ZIP and checksum using GitHub's built-in token. Use a new version and tag for each release.

## Build from source

Install a stable Rust toolchain that supports Edition 2024 (x64 MSVC), Visual Studio C++ Build Tools, and the Windows SDK. Run these commands in PowerShell from the repository root.

```powershell
rustup target add x86_64-pc-windows-msvc
.\package.ps1
```

The packaging script uses an isolated Cargo configuration directory and builds offline with the lockfile. It creates `dist/myth-bundle.zip` and two standalone archives, each with a SHA-256 file. Install from the ZIP, which contains the Python entry points, configuration files, and release build of the Rust DLL. The source tree does not include a compiled DLL.

## Installation and dual-display setup

1. From the Libre Panel installation directory, run `.\libre-panel.exe config path` to locate the folder containing `config.toml`. Quit Libre Panel and back up your configuration and any existing copy of the plugin.
2. Extract the ZIP into the `plugins` folder under the configuration directory. Check that both `plugins/myth-libusb0/plugin.toml` and `plugins/myth-libusb0/myth_libusb0/myth_usb.dll` exist.
3. To try the sample themes, copy both folders from [examples/themes](examples/themes) into the `themes` folder under the configuration directory. Keep your existing custom themes.
4. Run `.\libre-panel.exe plugins` and verify that both `myth.a08` and `myth.c03` show `ok`. In the panel settings, select the driver for each display from the table above. Use landscape orientation with 0° rotation. The plugin handles the wide display’s native pixel orientation.
5. If the UI has no driver selector for the secondary display, quit Libre Panel and merge the [dual-display example](examples/panels.toml) into your configuration. The example uses the small display as primary and the wide display as secondary. Set the primary driver in the existing `[device]` table and the secondary driver in its `[[panels]]` entry. Put the global `fps` setting before the first table.

To uninstall, switch to another working display driver, quit Libre Panel, and move the plugin folder out of `plugins`. You can also restore the configuration and plugin you backed up before installation.

## Touch widgets on the wide display

In **Design → Building blocks**, search for `myth.` or “Touch”. Drag a widget onto the canvas, save the theme, and send it to the panel. Each widget has a built-in icon. Choose images from the theme or upload them using the controls beside the image fields.

| Widget | Fields | Action |
| --- | --- | --- |
| Touch · Microphone | Enabled image, Muted image | Toggle mute on the default recording endpoint |
| Touch · Speaker | Enabled image, Muted image | Toggle mute on the default playback endpoint |
| Touch · Shut down | Image, Hold ms | Hold and release to request desktop confirmation |
| Touch · Restart | Image, Hold ms | Hold and release to request desktop confirmation |

**Power actions affect the entire PC.** Save your work first. The default hold is 1500 ms, adjustable from 1000 to 5000 ms. The Windows confirmation defaults to No and expires after 30 seconds. A short press, drag away or multiple contacts cancel the gesture. An amber dot indicates an unavailable audio endpoint. Without a muted image the plugin draws a slash over the enabled image.

Touch requires a 960 × 360 landscape `myth.c03` at 0° and one `374A:A401` controller using Windows HidUsb. Simulated displays and editor previews do not handle touch. Buttons follow the widget geometry. Overlap, occlusion, opacity effects or tiny icons can prevent activation. Use opaque images at least 40 × 40 and leave 12 pixels between buttons. If taps also affect the desktop, stop tapping, set `touch = false` under `["myth.c03"]` in `plugins/myth-touch/settings.toml`, restart and check Windows touch mapping.

**CPU usage on animated themes.** The four buttons declare `[render].independent-widgets` in `plugin.toml`. Libre Panel builds with support for this option skip the sensor history transfer for these widgets. Unpatched 0.9.9 builds still run the buttons but may use substantially more CPU as sensor history fills up. Updating the plugin alone cannot change how those builds prepare data.

## Frame rate and startup

Edit [settings.toml](plugins/myth-libusb0/settings.toml) in the installed plugin’s root folder, then restart Libre Panel. Each model has its own settings.

| Setting | Purpose | Allowed values |
| --- | --- | --- |
| `fps` | Target frame rate for the display | Integer from 1 to 60 |
| `warm_fps` | Frame rate during warm-up | Integer from 1 to the display’s `fps` |
| `warm_seconds` | Warm-up duration in seconds | Integer from 0 to 30 |

We recommend setting Libre Panel’s global `fps` to 30. At startup, the plugin waits at least 200 ms after each of the first two frames. During normal operation, it keeps only the latest pending frame for each display. A single thread handles USB writes sequentially. The actual update rate depends on the theme, how often the host supplies frames, and device speed.

**Known issue.** On some devices, the first USB chunk occasionally times out at startup with error `-116`. The host has successfully reconnected in the background during testing. The cause remains unknown. If the screen stays blank, check for other applications using the device, verify the video interface driver, and confirm the model. The plugin rejects multiple devices of the same model. Rescanning after a disconnect may briefly pause the other display.

## Development and testing

[myth-libusb0](plugins/myth-libusb0) contains the plugin entry points and Python ctypes bindings. [native](native) handles device identification, pixel conversion, scheduling, and USB communication. [tests](tests) covers encoding, device lifecycle, and host integration.

The following commands use 64-bit Python 3.11 or later and the plugin host bundled with the portable edition. Build the ZIP first and set `$app` to your installation directory. The tests use simulated devices by default, and host tests run with a temporary configuration.

```powershell
$app = 'C:\Apps\LibrePanel'
$env:CARGO_HOME = Join-Path $PWD 'native/target/cargo-home'
cargo test --manifest-path native/Cargo.toml --offline --locked
cargo build --manifest-path native/Cargo.toml --offline --locked --features simulate
python -m unittest discover -s tests -v
python tests/host.py "$app"
python tests/host.py "$app" --cli
python tests/parts.py "$app"
```

**Hardware tests replace the content on both displays.** Connect one device of each model and close all applications using them before running the tests you need. Never copy the simulation DLL into a production installation.

```powershell
python tests/host.py "$app" --hardware
cargo build --manifest-path native/Cargo.toml --offline --locked --release
python tests/startup.py --hardware --runs 2
python tests/cadence.py --hardware --seconds 45
```

The host test displays color bars and arrows through the bundled plugin host. The startup and cadence tests call the local release DLL directly to check repeated dual-display opens and sustained frame delivery. Throughput counts completed USB writes. It does not measure the physical refresh rate of the panels.

## License and attribution

This repository is licensed under the [GNU GPL v3](LICENSE).

Source: ChatGPT
