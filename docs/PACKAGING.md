# Packaging and releases

The `packaging/` directory builds the release artifacts:

| Script | Output |
|---|---|
| `packaging/build-deb.sh` | `dist/clutchbox_<version>_<arch>.deb` |
| `packaging/build-rpm.sh` | `dist/clutchbox-<version>-1.<arch>.rpm` |
| `packaging/build-appimage.sh` | `dist/ClutchBox-<version>-x86_64.AppImage` |
| `packaging/build-tarball.sh` | `dist/clutchbox-<version>-<arch>.tar.gz` and `dist/SHA256SUMS` |
| `packaging/build-all.sh` | All of the above |

Every package contains:

- `/usr/bin/clutchbox`, `/usr/bin/clutchbox-daemon`, `/usr/bin/clutchbox-ui`
- `/usr/share/applications/clutchbox.desktop`
- the 32, 128 and 512 px icons under `/usr/share/icons/hicolor/`
- `README.md` and `LICENSE` under `/usr/share/doc/clutchbox/`

The tarball contains the same `usr/` tree plus a copy of `install.sh` in
`/usr/share/doc/clutchbox/`. It is the artifact consumed by the standalone
graphical installer. `SHA256SUMS` covers every file currently in `dist/`, so the
installer can verify the tarball before extracting it.

The version is read from `rust/Cargo.toml`, so bump it there and tag the commit
with the same version (`v1.0.4`).

## Local build

```sh
bash packaging/build-tarball.sh
```

Requirements:

- Rust and the Tauri/WebKitGTK build dependencies (see `docs/INSTALL.md`).
- `dpkg-deb` for the `.deb`.
- `rpmbuild` for the `.rpm`.
- `curl` and FUSE (or `APPIMAGE_EXTRACT_AND_RUN=1`) for the AppImage.
- GNU `sha256sum` and `find` for the checksums.

Set `OUT` to change the output directory and `ARCH` to override the
architecture:

```sh
OUT=/tmp/clutchbox-packages ARCH=amd64 bash packaging/build-deb.sh
OUT=/tmp/clutchbox-packages ARCH=x86_64 bash packaging/build-tarball.sh
```

Set `APPIMAGETOOL` to use an existing `appimagetool` binary instead of
downloading the continuous release.

## Graphical installer

`install.sh` at the repository root is the single installation entry point:

```sh
curl -fsSLO https://github.com/1Dragon-0/clutchbox/releases/latest/download/install.sh
chmod +x install.sh
./install.sh
```

It detects the distribution and package manager, installs missing runtime or
build dependencies, asks for language, buffer storage, clips folder and optional
autostart, and installs under `/usr`. On SteamOS, whose root is read-only, it
installs into `~/.local` instead. In a checkout it compiles the local source;
when downloaded on its own it fetches `clutchbox-<version>-<arch>.tar.gz` and
checks it against `SHA256SUMS`.

The installer is attached to every release by the release workflow. It is also
copied to `/usr/share/doc/clutchbox/install.sh` (or
`~/.local/share/doc/clutchbox/install.sh` on SteamOS) so `--uninstall` remains
available after installation.

## Package dependencies

The `.deb` declares the Debian/Ubuntu runtime packages. The `.rpm` declares the
Fedora names. Fedora users need RPM Fusion enabled for `gstreamer1-libav` (AAC)
and, when VAAPI is not available, for `gstreamer1-plugins-ugly` (x264). The
installer only uses official repositories and prints the exact RPM Fusion
command when those packages are missing; it does not enable third-party
repositories automatically.

The AppImage does not bundle WebKitGTK, GStreamer or PipeWire: those are system
libraries with tight integration to the desktop, so the AppImage requires them
to be installed.

## GitHub Actions

- `.github/workflows/ci.yml` runs on every push to `main` and on pull requests:
  script syntax checks, installer dry-run, formatting, Clippy, tests and a
  release build.
- `.github/workflows/release.yml` runs on tags matching `v*`, builds the three
  packages plus the tarball, generates `SHA256SUMS`, and attaches everything and
  `install.sh` to a GitHub Release.

Create a release with:

```sh
git tag v1.0.4
git push origin v1.0.4
```

The release workflow uses the tag name for the release and the version from
`rust/Cargo.toml` for the artifacts. Keep them in sync. The installer expects the
tag to be the version with a `v` prefix and the tarball to be named
`clutchbox-<version>-<arch>.tar.gz`.

## Reproducibility

The packages are built on `ubuntu-24.04`, so their binaries link against glibc
2.39 and WebKitGTK 4.1. They run on Ubuntu 24.04+, Debian 13+ and current
Fedora. For older distributions, build from source on the target system with
`./install.sh --source`.
