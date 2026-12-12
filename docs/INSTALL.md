# Installation

ClutchBox is a Linux desktop application. It needs a running PipeWire server, a
ScreenCast portal and the GStreamer plugins used by the capture engine.

## Supported systems

- **Wayland** with PipeWire and `xdg-desktop-portal` (recommended).
- **X11** works for capture through the portal, but game detection is more
  limited.
- Primary target: **Hyprland** on Arch / CachyOS. The window detector also
  supports wlroots compositors, KDE Plasma, Sway, GNOME and X11.
- **SteamOS 3** in Desktop Mode (KDE Plasma). It installs to `~/.local` and
  survives OS updates; Gaming Mode is not supported because gamescope does not
  expose the ScreenCast or GlobalShortcuts portals.

The UI is built with WebKitGTK 4.1, so Debian 12 and Ubuntu 24.04 or newer are
required for the prebuilt packages. The installer can compile from source when
you run it from a git checkout.

## Graphical installer

The recommended way to install ClutchBox is `install.sh`:

```sh
curl -fsSLO https://github.com/1Dragon-0/clutchbox/releases/latest/download/install.sh
chmod +x install.sh
./install.sh
```

The installer is a single Zenity/GTK wizard. It falls back to `kdialog`, then to
`whiptail` or plain terminal prompts when no graphical session is available.

The wizard:

1. Asks for the installer and application language: Spanish, English or Russian.
2. Detects the distribution, architecture and package manager.
3. Shows the packages that are missing and installs them with `pacman`, `apt`,
   `dnf` or `zypper` after confirmation.
4. Lets you choose RAM or disk for the replay buffer.
5. Lets you choose the library folder. Clips are written to a `Clips`
   subfolder. The default follows the application logic:
   `~/Vídeos/ClutchBox` when `~/Vídeos` exists, otherwise
   `~/Videos/ClutchBox`.
6. Offers optional autostart and opening ClutchBox when the installation ends.
7. Installs the three binaries, the desktop entry and the icons under `/usr`.

Administrator permissions are requested through `pkexec` in graphical sessions
and through `sudo` in the terminal. Do not run the installer as root; it refuses
to do so and preserves your user configuration.

When `install.sh` is executed from a git checkout it compiles the local source.
When it is downloaded on its own it fetches the release tarball and verifies its
`SHA256SUMS` checksum.

### Installer options

```sh
./install.sh --help
```

| Option | Effect |
|---|---|
| `--lang=es\|en\|ru` | Set the installer and application language |
| `--storage=ram\|disk` | Set the replay-buffer storage |
| `--clips=PATH` | Set the library folder |
| `--autostart` / `--no-autostart` | Enable or disable autostart |
| `--launch` / `--no-launch` | Open ClutchBox after installing |
| `--source` | Compile from the local checkout |
| `--release[=TAG]` | Download the official release tarball |
| `--no-deps` | Do not install system packages |
| `--cli` | Force the terminal interface |
| `--yes` | Accept defaults without prompting |
| `--dry-run` | Show the plan without changing anything |
| `--uninstall` | Remove a system or user installation |

`--uninstall` keeps the clips and the configuration by default. Add
`--remove-config` to delete `~/.config/clutchbox`, the state and the cache, or
`--remove-clips` to delete the clip library. The autostart entry is always
removed.

The installer also copies itself to
`/usr/share/doc/clutchbox/install.sh` (or
`~/.local/share/doc/clutchbox/install.sh` for a user installation), so the
uninstaller remains available:

```sh
/usr/share/doc/clutchbox/install.sh --uninstall
```

## Packages

The release also ships `.deb`, `.rpm` and `.AppImage` files:

```sh
sudo apt install ./clutchbox_1.0.3_amd64.deb
sudo dnf install ./clutchbox-1.0.3-1.x86_64.rpm
chmod +x ClutchBox-1.0.3-x86_64.AppImage
./ClutchBox-1.0.3-x86_64.AppImage
```

The packages install the same files under `/usr`. The AppImage still uses the
system WebKitGTK, GStreamer and PipeWire libraries, so those must be installed.

Fedora users need RPM Fusion for AAC and x264. The installer only uses official
repositories and prints the exact command when those packages are missing:

```sh
sudo dnf install gstreamer1-libav gstreamer1-plugins-ugly
```

openSUSE users need Packman for the full AAC and x264 codec builds. The
installer only uses the OSS repository.

### SteamOS

SteamOS 3 is Arch-based but immutable: `/usr` is read-only and every OS update
replaces it. The installer detects SteamOS and installs ClutchBox as a user
application:

- binaries in `~/.local/bin`
- desktop entry and icons in `~/.local/share`
- `~/.config/clutchbox` and the clips folder as usual

Dependencies are installed with `pacman` from Valve's repositories. The
installer disables the read-only root, installs the packages and enables it
again when it finishes. SteamOS removes those packages on every update, so the
installer saves `~/.local/share/clutchbox/steamos-deps.sh`; run it after each
update:

```sh
~/.local/share/clutchbox/steamos-deps.sh
```

Use ClutchBox in Desktop Mode with KDE Plasma. Gaming Mode runs gamescope, which
does not expose the ScreenCast or GlobalShortcuts portals, so capture and
hotkeys do not work there. The AppImage is not useful on SteamOS unless the
WebKitGTK, GStreamer and PipeWire libraries are already installed.

## Build dependencies

The installer installs these automatically when compiling. For a manual build:

### Arch / CachyOS

```sh
sudo pacman -S --needed gcc make pkgconf gstreamer gst-plugins-base \
  gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav \
  gst-plugin-pipewire pipewire wireplumber ffmpeg webkit2gtk-4.1 gtk3 \
  libayatana-appindicator xdg-desktop-portal
```

### Debian / Ubuntu 24.04+

```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev \
  libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
  gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav \
  gstreamer1.0-pipewire pipewire wireplumber ffmpeg xdg-desktop-portal
```

### Fedora

```sh
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config webkit2gtk4.1-devel \
  gtk3-devel libayatana-appindicator-gtk3-devel librsvg2-devel libxdo-devel \
  gstreamer1-devel gstreamer1-plugins-base-devel gstreamer1-plugins-good \
  gstreamer1-plugins-bad-free pipewire-gstreamer pipewire wireplumber \
  ffmpeg-free xdg-desktop-portal
```

### openSUSE Leap 16+ / Tumbleweed

```sh
sudo zypper install gcc gcc-c++ make pkgconf-pkg-config \
  'pkgconfig(webkit2gtk-4.1)' gtk3-devel libayatana-appindicator3-devel \
  librsvg-devel xdotool-devel gstreamer-devel gstreamer-plugins-base-devel \
  gstreamer-plugins-good gstreamer-plugins-bad gstreamer-plugins-ugly \
  gstreamer-plugins-libav gstreamer-plugin-pipewire pipewire wireplumber \
  ffmpeg xdg-desktop-portal
```

## Build and install manually

```sh
git clone https://github.com/1Dragon-0/clutchbox.git
cd clutchbox
./install.sh --source
```

Or build the workspace and copy the files yourself:

```sh
cd rust
cargo build --release
```

Install the three binaries in the same directory:

```sh
sudo install -Dm755 target/release/clutchbox        /usr/bin/clutchbox
sudo install -Dm755 target/release/clutchbox-daemon /usr/bin/clutchbox-daemon
sudo install -Dm755 target/release/clutchbox-ui     /usr/bin/clutchbox-ui
sudo install -Dm644 ../assets/clutchbox.desktop     /usr/share/applications/clutchbox.desktop
sudo install -Dm644 crates/clutchbox-ui/icons/icon.png \
  /usr/share/icons/hicolor/512x512/apps/clutchbox.png
```

The UI and the CLI look for the daemon next to their own executable and then in
`PATH`.

## First run

Launch **ClutchBox** from your application menu or run:

```sh
clutchbox
```

The portal asks which screen to share. Pick the monitor you use for games. The
choice is remembered by the portal; if you change monitors, use **Settings →
Choose screen again** (or `clutchbox reset-capture`).

The default clips folder is created by the installer. You can change the
library folder later in **Settings**.

## Autostart

The installer can create `~/.config/autostart/clutchbox.desktop` with
`clutchbox --background`, which starts the UI hidden in the tray. The checkbox
is optional and can be changed later by rerunning the installer or by editing
that file.

On Hyprland you can use the same command in your compositor configuration:

```ini
exec-once = clutchbox --background
```

## Hotkeys

The values in **Settings → Hotkeys** are applied through the system
**GlobalShortcuts** portal. On Hyprland, ClutchBox creates the binds at runtime
with `hyprctl`; on KDE, GNOME and other desktops, the portal asks you to confirm
the keys and stores them in the desktop settings.

Save the settings to apply a new key, and run `clutchbox hotkeys` to check the
active backend. If the portal is unavailable, install `xdg-desktop-portal` and
the portal for your desktop (for example `xdg-desktop-portal-hyprland`).

## Troubleshooting

### The portal does not offer my monitor

Restart the portal and try again:

```sh
systemctl --user restart xdg-desktop-portal xdg-desktop-portal-hyprland
```

On Hyprland the portal may not expose a monitor id; with a single stream
ClutchBox falls back to the monitor selected in Settings.

### A clip has no game audio

Check that the monitor is not muted and that the capture stream is not muted or
at 0 %:

```sh
pactl list short sources
pactl list source-outputs
```

Start the daemon with `CLUTCHBOX_DEBUG_AV=1` to log the audio branches and the
watchdog decisions:

```sh
pkill -f clutchbox-daemon
CLUTCHBOX_DEBUG_AV=1 clutchbox-daemon
```

The log is `~/.cache/clutchbox/daemon.log`.

Long clips with periodic cuts or silent stretches are usually the monitor
capture starving at the sink's small PipeWire quantum. ClutchBox captures
audio through PipeWire's Pulse server by default: it still runs inside the
PipeWire graph and shares its clock with the video, but keeps a 400 ms buffer
per stream (20 ms fragments) so late scheduling does not lose samples.
`CLUTCHBOX_AUDIO_PIPEWIRE=1` forces the direct `pipewiresrc` capture
(`node.latency=4800/48000`) for comparison; `CLUTCHBOX_AUDIO_PULSE=1` forces
the Pulse path on systems without PipeWire.

### The UI does not start

Run it from a terminal to see the error:

```sh
clutchbox-ui
```

Check that WebKitGTK 4.1 is installed (`pkg-config --modversion
webkit2gtk-4.1`).

### Hardware encoding falls back to x264

VAAPI needs a working `/dev/dri/renderD*` device and the GStreamer VAAPI
plugins. ClutchBox automatically falls back to x264 if VAAPI is unavailable.

### The installer cannot download the release

The standalone installer needs `curl` and network access. From a checkout, use
`./install.sh --source` to compile instead. You can also install `curl` first
and rerun the installer.
