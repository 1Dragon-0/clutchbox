# Architecture

ClutchBox is a Rust workspace with three binaries and a small set of libraries.
The daemon owns the capture engine and the library; the UI and the CLI are
clients of the daemon over a Unix socket.

## Processes

| Binary | Role |
|---|---|
| `clutchbox-daemon` | Long-running capture engine, ring buffer, library, IPC server |
| `clutchbox-ui` | Tauri 2 window and tray icon; talks to the daemon |
| `clutchbox` | CLI for scripts, hotkeys and automation; can also start the UI |

The UI and the CLI call `ipc::ensure_daemon()` before their first request. It
pings the socket, and if nobody answers it starts `clutchbox-daemon` from the
same directory as the current executable or from `PATH`.

## Crates

| Crate | Contents |
|---|---|
| `clutchbox-capture` | GStreamer engine, PipeWire portal session, ring buffer, MP4 writer |
| `clutchbox-core` | Config, IPC, daemon, library, recorder supervisor, game/window detection, audio, trim, share, GlobalShortcuts |
| `clutchbox-cli` | `clutchbox` command-line interface |
| `clutchbox-daemon` | Thin `main` around `clutchbox_core::daemon::run` |
| `clutchbox-ui` | Tauri application, tray menu and web UI |

## Capture pipeline

1. `clutchbox-capture::portal` opens an `org.freedesktop.portal.ScreenCast`
   session and receives a PipeWire file descriptor plus the stream geometry.
2. `engine` builds a GStreamer pipeline:
   - `pipewiresrc` for the selected monitor.
   - Video: `videoconvert`/`videoscale` to the configured size, then VAAPI
     H.264 or `x264enc`; the encoded stream is split to the MP4 writer and to an
     `appsink` that feeds the ring buffer.
   - Audio: one `pulsesrc` per source (desktop monitor and/or microphone)
     against PipeWire's Pulse server, with a 400 ms server-side buffer and
     20 ms fragments; then `audioconvert`/`audioresample` to 48 kHz stereo,
     `audiobuffersplit` + `queue` per branch, `amix`, a limiter and
     `avenc_aac` at 160 kbit/s. Without PipeWire (or with
     `CLUTCHBOX_AUDIO_PIPEWIRE=1`) the sources fall back to `pipewiresrc`
     with `node.latency=4800/48000`.
3. The encoded packets are stored in a ring buffer, either in RAM or in
   segment files on disk. The ring keeps keyframes and timestamps so a clip can
   start at a valid H.264 keyframe.
4. Saving a clip copies the last *N* seconds from the ring into an
   `mp4mux` pipeline (`mux.rs`) without stopping the capture.

The engine probes the audio branches at the mixer input and at the mixer
output (`@mix`). If a branch or the whole mix stays silent while an audio sink
is playing, the daemon watchdog first tries to undo a muted or zero-volume
capture stream, and otherwise restarts the engine.

Audio capture goes through the Pulse server that PipeWire exposes by default.
That server is still inside the PipeWire graph and the pipeline uses its clock
(`GstPulseSrcClock`, shared with video, so A/V does not drift), but it keeps
400 ms of audio per stream. Capturing the sink monitor with `pipewiresrc`
directly delivers blocks at the sink quantum (typically 5.3 ms); under load
those blocks arrive late or are lost, and `audiomixer` then drops the lagging
branch or emits long stretches of silence even with a large mixer latency.
`CLUTCHBOX_AUDIO_PIPEWIRE=1` forces the direct `pipewiresrc` path,
`CLUTCHBOX_AUDIO_PULSE=1` forces the Pulse path even without PipeWire.

## A/V synchronisation

The audio branch has a larger and variable latency than video. The engine
estimates that latency from the audio `appsink` and publishes it in an atomic
value. The video PTS is corrected by a small target-following PLL so the
encoded video and audio stay aligned as the mixer latency settles. The debug
log (`CLUTCHBOX_DEBUG_AV=1`) prints `av Video`/`av Audio` lines with PTS,
pipeline time and the current correction.

## Library

`clutchbox-core::library` stores clip metadata in SQLite at
`~/.local/state/clutchbox/library.db`. It indexes the configured clip
directory, generates thumbnails and previews with FFmpeg, and applies optional
size/age limits. Favorites are never removed by the automatic limits.

Trimming uses FFmpeg and writes a new clip. Sharing uploads explicitly to
catbox, litterbox or 0x0.st and returns the public URL; nothing is uploaded
unless the user asks for it.

## Window and game detection

`clutchbox-core::window` tries several backends in order: Hyprland
(`hyprctl`), wlroots foreign-toplevel, KDE Plasma window management, kdotool,
Sway, X11 and GNOME. The class/title are matched against the include and
exclude lists in the configuration. The recorder starts and stops the buffer
when a game window becomes active or exits, according to the configured
behaviour.

## IPC

The daemon listens on `$XDG_RUNTIME_DIR/clutchbox/clutchbox.sock`. Messages are
one JSON object per line:

```json
{"cmd":"clip","seconds":30}
{"ok":true,"data":{"path":"/home/user/Videos/ClutchBox/Clips/Replay_....mp4"}}
```

Requests are defined by the `Request` enum in `clutchbox-core/src/ipc.rs`.
Responses always contain `ok` and optionally `data` or `error`. The socket is
created with user-only permissions.

## Configuration

The daemon reads `~/.config/clutchbox/config.toml` at startup and on updates.
Unknown or missing fields fall back to defaults, so the file can be edited by
hand. The UI sends a `ConfigPatch` for partial updates. Capture changes restart
the engine; library limits are applied after each save.

## UI

`clutchbox-ui` embeds a plain HTML/CSS/JavaScript UI (`ui/`) in a Tauri 2
webview. There is no frontend build step. The interface is translated into
Spanish, English and Russian in `ui/i18n.js`. The tray menu exposes status,
open, clip, record, buffer and quit.

## Privacy

ClutchBox does not send telemetry. Capture stays local, the library is a local
SQLite file, and the only network requests are the share uploads the user
explicitly triggers.
