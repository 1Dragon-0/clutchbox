# ClutchBox

ClutchBox is a native Linux replay-buffer and game-clip recorder. It keeps the
last 60 seconds of your screen and audio in memory (or on disk), so you can save
a clip after something interesting happens without recording the whole session.

Built with Rust, GStreamer and Tauri 2. Capture goes through the PipeWire
ScreenCast portal; video is encoded as H.264 with VAAPI hardware acceleration
(x264 fallback) and audio as AAC.

## Features

- 60-second replay buffer, configurable, in RAM or on disk
- 1080p60 H.264 by default, VAAPI encoding with automatic x264 fallback
- Desktop audio (monitor) and microphone mixed into a single AAC track
- Manual clips, recording sessions and automatic buffering while a game runs
- Clip library with favorites, renaming, trimming and share links
- Tray icon, single-instance UI, Spanish / English / Russian interface
- CLI for scripts, compositor hotkeys and automation
- Game detection for Hyprland, wlroots, KDE Plasma, Sway, GNOME and X11
- No telemetry

## Performance

### Replay buffer: RAM vs disk

The 60-second buffer can live in RAM or in temporary segments on disk. These
are real measurements with a 1920×1080 capture at 60 fps, H.264 VAAPI at
25 Mbps and a 60-second buffer:

| | RAM (`buffer_storage = "ram"`) | Disk (`buffer_storage = "disk"`) |
|---|---|---|
| Daemon memory (PSS) | ~250 MB | ~60 MB (~90 MB RSS) |
| Where the buffer lives | ~190 MB of RAM | ~206 MiB under `~/.cache/clutchbox/ring` |
| Disk writes while buffering | none | ~3 MB/s (~11 GB per hour) |
| Buffer after a daemon crash | lost | segments stay on disk, but are not replayed automatically |
| SSD and cache folder | untouched | continuous writes for the whole session |

Both modes save a clip instantly. `"ram"` is the fastest option and keeps
everything in memory, so the buffer is gone if the daemon dies. `"disk"`
keeps only metadata in RAM and streams keyframe-aligned segments to the cache
folder, which is the lower-memory choice and avoids holding the whole buffer
in RAM; the trade-off is continuous writing to the SSD.

The UI adds about 35 MB (PSS) when it is only in the tray. Opening the window
starts WebKit, which brings the total to about 275 MB; closing the window back
to the tray releases it again.

### Demo clips

The main screen with the clip library open, buffering in disk mode:

[![ClutchBox home screen with the clip library](docs/media/ui-example.gif)](docs/media/ui-example.mp4)

The replay buffer running over a game, with a system monitor on the left
showing the daemon at ~59 MB of resident memory. The clip was saved from the
buffer with the hotkey and contains both video and desktop audio:

[![ClutchBox replay buffer over a game](docs/media/example.gif)](docs/media/example.mp4)

Both are 1080p60 captures downsized to 720p30 for the README. Click a preview
to open the full MP4.

## Requirements

- Linux with PipeWire and `xdg-desktop-portal`
- GStreamer 1.24+ with the base, good, bad and ugly plugin sets and the
  PipeWire plugin
- FFmpeg (trimming and thumbnails)
- WebKitGTK 4.1 and GTK 3 for the UI
- A supported compositor for game detection; Hyprland is the primary target

## Install

### Graphical installer (recommended)

Download `install.sh` from
[Releases](https://github.com/1Dragon-0/clutchbox/releases/latest), make it
executable and run it:

```sh
curl -fsSLO https://github.com/1Dragon-0/clutchbox/releases/latest/download/install.sh
chmod +x install.sh
./install.sh
```

The wizard detects your distribution and package manager, installs missing
dependencies, and asks for the installer language (Spanish, English or
Russian), the replay-buffer storage (RAM or disk), the clips folder, and whether
to enable autostart. It installs system-wide under `/usr` and asks for
administrator permissions only when needed. SteamOS is the exception: it
installs into `~/.local` (see below).

From a git checkout, `./install.sh` compiles the local code. Use
`./install.sh --release` to download the official tarball instead. Other useful
options:

```sh
./install.sh --help
./install.sh --dry-run
./install.sh --uninstall
```

The uninstaller removes the application and its autostart entry, and keeps your
clips and configuration unless you explicitly ask to delete them.

### Packages

The same release also ships `.deb`, `.rpm` and `.AppImage` files if you prefer
your package manager.

Debian / Ubuntu 24.04+:

```sh
sudo apt install ./clutchbox_1.0.4_amd64.deb
```

Fedora:

```sh
sudo dnf install ./clutchbox-1.0.4-1.x86_64.rpm
```

AppImage:

```sh
chmod +x ClutchBox-1.0.4-x86_64.AppImage
./ClutchBox-1.0.4-x86_64.AppImage
```

The AppImage still uses the system WebKitGTK, GStreamer and PipeWire
libraries, so those must be installed.

### SteamOS

SteamOS 3 has a read-only root, so ClutchBox does not install under `/usr`.
The installer detects SteamOS and installs into `~/.local`, which survives
system updates:

- Binaries: `~/.local/bin` (all three must stay together)
- Desktop entry and icons: `~/.local/share`
- Configuration, library and clips: the usual user folders

The runtime dependencies (WebKitGTK, GStreamer, FFmpeg and the KDE portal) come
from Valve's repositories. The installer temporarily disables the read-only
root, installs them with `pacman` and enables it again when it finishes. Those
system packages are erased by every SteamOS update, so the installer saves
`~/.local/share/clutchbox/steamos-deps.sh`: run it again after updating.

Use **Desktop Mode**. Gaming Mode (gamescope) does not expose the ScreenCast
and GlobalShortcuts portals, so the capture and the hotkeys do not work there.

### Distribution notes

The installer reads `/etc/os-release` and uses the native package manager for
the detected distribution, so a Fedora system that also has `apt-rpm` installed
still uses `dnf`.

- **Fedora**: `gstreamer1-plugins-ugly` and `gstreamer1-libav` (AAC and x264)
  come from [RPM Fusion](https://rpmfusion.org/Configuration). The installer
  never enables third-party repositories; it prints the exact `dnf install`
  command when those packages are missing.
- **openSUSE**: the installer uses `zypper` with the OSS repository on Leap 16+
  and Tumbleweed. For AAC and x264, the full codec builds come from
  [Packman](https://en.opensuse.org/SDB:Installing_codecs_from_Packman_repositories);
  the installer never enables Packman.
- **Arch Linux**: the installer uses `pacman` and the official repositories.
- **Immutable Fedora** (Silverblue, Kinoite, Bazzite): `/usr` is read-only. Use
  the AppImage or install ClutchBox inside a Toolbox/Distrobox; the installer
  stops with an explanation instead of failing halfway.
- **Unknown distribution**: run `./install.sh --dry-run` to see the detected
  system and package manager before changing anything.

### From source

The installer handles the build dependencies and Rust toolchain automatically.
For a manual build, install the development packages listed in
[docs/INSTALL.md](docs/INSTALL.md), then:

```sh
git clone https://github.com/1Dragon-0/clutchbox.git
cd clutchbox
./install.sh --source
```

Or build and install by hand:

```sh
cd rust
cargo build --release

sudo install -Dm755 target/release/clutchbox        /usr/bin/clutchbox
sudo install -Dm755 target/release/clutchbox-daemon /usr/bin/clutchbox-daemon
sudo install -Dm755 target/release/clutchbox-ui     /usr/bin/clutchbox-ui
sudo install -Dm644 ../assets/clutchbox.desktop     /usr/share/applications/clutchbox.desktop
sudo install -Dm644 crates/clutchbox-ui/icons/icon.png \
  /usr/share/icons/hicolor/512x512/apps/clutchbox.png
```

All three binaries must be in the same directory (or in `PATH`); the UI and the
CLI start the daemon from their sibling directory.

## First run

Launch **ClutchBox** from your application menu or run `clutchbox`.

1. The first time, the desktop portal asks which screen to share. Pick the
   monitor you play on.
2. Choose the monitor, resolution, frame rate, audio sources and buffer length
   in **Settings**.
3. Keep the buffer running. Press the clip hotkey after a good moment, or use
   **Save clip** in the UI.

Clips are stored in `~/Vídeos/ClutchBox/Clips` (or `~/Videos/...` if that is
your localized folder).

### Hotkeys

The hotkeys in **Settings** are real. ClutchBox registers them through the
system **GlobalShortcuts** portal, so the same mechanism works on Hyprland,
KDE, GNOME and other Wayland desktops.

- On Hyprland, ClutchBox binds the configured keys at runtime with `hyprctl`
  and does not edit your compositor files. Use the `SUPER + ALT + F8` format.
- On KDE, GNOME and other desktops, the portal asks you to confirm the keys the
  first time and stores them in the desktop settings.

Save the settings to apply a new key. `clutchbox hotkeys` shows the active
backend and triggers.

## CLI

```sh
clutchbox status              # buffer / recording state
clutchbox clip                # save the whole buffer
clutchbox clip 30             # save the last 30 seconds
clutchbox record toggle       # start / stop a recording session
clutchbox buffer toggle       # start / stop the replay buffer
clutchbox list                # list the library
clutchbox favorite <file>     # mark a clip as favorite
clutchbox trim <file> --start 5 --end 20
clutchbox share <file>        # upload and print a public link
clutchbox ping                # check that the daemon responds
```

Run `clutchbox --help` for the full command list.

## Configuration and data

| What | Path |
|---|---|
| Configuration | `~/.config/clutchbox/config.toml` |
| Library database | `~/.local/state/clutchbox/library.db` |
| Cache, logs, thumbnails | `~/.cache/clutchbox/` |
| IPC socket | `$XDG_RUNTIME_DIR/clutchbox/clutchbox.sock` |
| Clips | `~/Vídeos/ClutchBox/Clips` |

The daemon log is `~/.cache/clutchbox/daemon.log`. Set
`CLUTCHBOX_DEBUG_AV=1` before starting the daemon to log audio/video timing.

## Build and test

```sh
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```

Packaging scripts live in `packaging/` and are documented in
[docs/PACKAGING.md](docs/PACKAGING.md).

## Documentation

- [Installation](docs/INSTALL.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Packaging and releases](docs/PACKAGING.md)

## Contributing

Issues and pull requests are welcome. Please keep the code free of comments,
run `cargo fmt` and `cargo clippy` before sending a patch, and describe the
distribution and compositor you tested on.

## License

ClutchBox is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version.

See [LICENSE](LICENSE) for the full text.

## Development environment

The measurements above come from one machine. Hardware, compositor and plugin
versions all move them, so treat the table as a reference point:

| | |
|---|---|
| Distribution | CachyOS (Arch-based), kernel 7.3 |
| Desktop | Hyprland 0.57 on Wayland, `xdg-desktop-portal-hyprland` 1.5 |
| CPU | AMD Ryzen 5 8600G (12 threads) |
| GPU | AMD Radeon RX 9070 XT, Mesa 26.3, VAAPI |
| Memory | 16 GB |
| Display | 1920×1080 (DP-3 at 180 Hz, captured at 60 fps), scale 1 |
| Stack | GStreamer 1.28, PipeWire 1.6, WebKitGTK 2.54 |
| Filesystem | btrfs |

Capture runs at 1080p60 even though the monitor refreshes at 180 Hz. The
buffer uses H.264 VAAPI CBR at 25 Mbps over 60 seconds, with desktop audio and
microphone mixed into one stereo AAC track. A different compositor, GPU driver,
encoder (x264 fallback) or buffer length changes both memory and disk-write
figures.

---

## Nota en español

ClutchBox es un grabador de clips con búfer de repetición para Linux: mantiene
los últimos 60 segundos en memoria y los guarda cuando pulsas el atajo, sin
grabar toda la partida. Usa PipeWire, GStreamer y una interfaz Tauri.

La forma recomendada es el instalador gráfico de
[Releases](https://github.com/1Dragon-0/clutchbox/releases/latest):

```sh
curl -fsSLO https://github.com/1Dragon-0/clutchbox/releases/latest/download/install.sh
chmod +x install.sh
./install.sh
```

Detecta la distribución, instala las dependencias que falten y te deja elegir
idioma, búfer en RAM o disco, carpeta de clips y autostart. También hay `.deb`,
`.rpm` y `.AppImage`, o puedes compilar con `./install.sh --source`. Para
desinstalar, usa `./install.sh --uninstall`; los clips y la configuración se
conservan salvo que pidas borrarlos. La primera vez el portal te pedirá qué
pantalla compartir. Por defecto los clips se guardan en
`~/Vídeos/ClutchBox/Clips`.

Lectura de SteamOS: usa el **modo Escritorio** (KDE). El instalador detecta
SteamOS, coloca la aplicación en `~/.local` (sobrevive a las actualizaciones) e
instala las dependencias con `pacman`; como se borran en cada actualización,
guarda `~/.local/share/clutchbox/steamos-deps.sh` para volver a ejecutarlo. El
modo Juego (gamescope) no expone los portales de captura ni de atajos, así que
no es compatible.

Licencia GPL-3.0-or-later. Copyright (C) 2026 1Dragon-0.
