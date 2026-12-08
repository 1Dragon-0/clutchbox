use crate::config::Config;
use crate::games;
use crate::ipc::{Action, Request, Response, MAX_MESSAGE};
use crate::library::Library;
use crate::paths;
use crate::recorder::Recorder;
use crate::shortcuts::{ShortcutAction, Shortcuts};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
struct State {
    config: Config,
    recorder: Recorder,
    library: Library,
    shortcuts: Option<Shortcuts>,
}
impl State {
    fn new() -> Result<Self> {
        let config = Config::load();
        let recorder = Recorder::new(config.clone());
        let library = Library::open(&config)?;
        Ok(Self {
            config,
            recorder,
            library,
            shortcuts: None,
        })
    }
}
fn to_response<T: Serialize>(result: Result<T>) -> Response {
    match result {
        Ok(value) => match serde_json::to_value(value) {
            Ok(data) => Response::ok(data),
            Err(error) => Response::err(error.to_string()),
        },
        Err(error) => Response::err(format!("{error:#}")),
    }
}
fn handle_buffer(state: &State, action: Action) -> Response {
    match action {
        Action::Status => Response::ok(json!({ "buffer" : state.recorder.buffer_running() })),
        Action::On => to_response(
            state
                .recorder
                .start_buffer()
                .map(|_| json!({ "buffer" : true, "message" : "buffer activo" })),
        ),
        Action::Off => to_response(
            state
                .recorder
                .stop_buffer()
                .map(|_| json!({ "buffer" : false, "message" : "buffer desactivado" })),
        ),
        Action::Toggle => {
            if state.recorder.buffer_running() {
                handle_buffer(state, Action::Off)
            } else {
                handle_buffer(state, Action::On)
            }
        }
    }
}
fn handle_record(state: &State, action: Action) -> Response {
    match action {
        Action::Status => Response::ok(json!({ "recording" : state.recorder.recording_active() })),
        Action::On => to_response(
            state
                .recorder
                .ensure_buffer()
                .and_then(|_| state.recorder.start_recording())
                .map(|game| json!({ "recording" : true, "game" : game })),
        ),
        Action::Off => {
            let game = state.recorder.current_game();
            to_response(state.recorder.stop_recording().and_then(|path| {
                if let Some(path) = path {
                    let game = if game.is_empty() {
                        None
                    } else {
                        Some(game.as_str())
                    };
                    let clip = state.library.register(&path, game, Some("recording"))?;
                    apply_library_limits(state);
                    Ok(json!({ "recording" : false, "clip" : clip }))
                } else {
                    Ok(json!({ "recording" : false }))
                }
            }))
        }
        Action::Toggle => {
            if state.recorder.recording_active() {
                handle_record(state, Action::Off)
            } else {
                handle_record(state, Action::On)
            }
        }
    }
}
fn handle_clip(state: &State, seconds: Option<u32>, notify: bool) -> Response {
    let result = (|| -> Result<crate::library::Clip> {
        let _ = state.recorder.ensure_buffer();
        let path = state.recorder.save_clip(seconds)?;
        let activity = crate::capture::audio_activity();
        log_daemon(&format!("clip: audio [{}]", summarize_activity(&activity)));
        let game = games::detect_game(&state.config)
            .map(|game| game.name)
            .unwrap_or_default();
        let game = if game.is_empty() {
            None
        } else {
            Some(game.as_str())
        };
        let clip = state.library.register(&path, game, Some("clip"))?;
        apply_library_limits(state);
        Ok(clip)
    })();
    if notify && state.config.behavior.notify {
        match &result {
            Ok(clip) => crate::notify::clip_saved(
                &state.config.ui.language,
                &clip.title(),
                &clip.duration_text(),
                &clip.size_text(),
                &clip.path,
            ),
            Err(error) => {
                crate::notify::clip_failed(&state.config.ui.language, &format!("{error:#}"))
            }
        }
    }
    to_response(result)
}
fn apply_library_limits(state: &State) {
    let library = &state.config.library;
    match state
        .library
        .enforce_limits(library.max_size_gb, library.keep_days)
    {
        Ok(removed) if !removed.is_empty() => log_daemon(&format!(
            "biblioteca: {} clip(s) borrados por los límites ({} GB / {} días)",
            removed.len(),
            library.max_size_gb,
            library.keep_days
        )),
        Ok(_) => {}
        Err(error) => log_daemon(&format!(
            "biblioteca: no se pudieron aplicar los límites: {error:#}"
        )),
    }
}
fn handle_scan(state: &State) -> Response {
    let result = (|| -> Result<Vec<crate::library::Clip>> {
        state.library.scan()?;
        apply_library_limits(state);
        state.library.list(None)
    })();
    to_response(result)
}
fn handle_delete(state: &State, path: &str, trash: bool) -> Result<serde_json::Value> {
    let file = resolve_in_library(state, path)?;
    let clip = state
        .library
        .get(&file)?
        .with_context(|| format!("{} no está en la biblioteca", file.display()))?;
    state.library.delete(&clip, trash)?;
    Ok(json!({ "deleted" : true, "path" : clip.path }))
}
fn handle_favorite(state: &State, path: &str, favorite: bool) -> Result<crate::library::Clip> {
    let file = resolve_in_library(state, path)?;
    state.library.set_favorite(&file, favorite)?;
    state
        .library
        .get(&file)?
        .with_context(|| format!("{} no está en la biblioteca", file.display()))
}
fn handle_rename(state: &State, path: &str, name: &str) -> Result<crate::library::Clip> {
    let file = resolve_in_library(state, path)?;
    state.library.rename(&file, name)?;
    state
        .library
        .get(&file)?
        .with_context(|| format!("{} no está en la biblioteca", file.display()))
}
fn handle_request(state: &mut State, request: Request) -> Response {
    match request {
        Request::Ping => Response::ok("pong"),
        Request::Status => Response::ok(state.recorder.status_value()),
        Request::Clip { seconds, notify } => handle_clip(state, seconds, notify.unwrap_or(true)),
        Request::Buffer { action } => handle_buffer(state, action),
        Request::Record { action } => handle_record(state, action),
        Request::List { limit } => to_response(state.library.list(limit)),
        Request::Scan => handle_scan(state),
        Request::Monitors => Response::ok(monitors_value()),
        Request::Hotkeys => to_response(Ok::<_, anyhow::Error>(
            state
                .shortcuts
                .as_ref()
                .map(Shortcuts::status)
                .unwrap_or_default(),
        )),
        Request::UpdateConfig { patch } => handle_update_config(state, *patch),
        Request::ResetCapture => handle_reset_capture(state),
        Request::Trim {
            path,
            start,
            end,
            precise,
        } => to_response(handle_trim(state, &path, start, end, precise)),
        Request::Share {
            path,
            service,
            expiry_hours,
        } => to_response(handle_share(state, &path, service, expiry_hours)),
        Request::Delete { path, trash } => {
            to_response(handle_delete(state, &path, trash.unwrap_or(true)))
        }
        Request::Favorite { path, favorite } => {
            to_response(handle_favorite(state, &path, favorite))
        }
        Request::Rename { path, name } => to_response(handle_rename(state, &path, &name)),
        Request::Open { .. } => {
            Response::err("La UI Tauri todavía no está conectada a este daemon.")
        }
        Request::Quit => Response::ok("adios"),
    }
}
fn spawn_shortcut_action(state: Arc<Mutex<State>>, action: ShortcutAction) {
    thread::spawn(move || {
        let guard = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let response = match action {
            ShortcutAction::Clip => handle_clip(&guard, None, true),
            ShortcutAction::Record => handle_record(&guard, Action::Toggle),
            ShortcutAction::Buffer => handle_buffer(&guard, Action::Toggle),
        };
        if !response.ok {
            log_daemon(&format!(
                "atajo {}: {}",
                action.id(),
                response.error.unwrap_or_default()
            ));
        }
    });
}

fn monitors_value() -> serde_json::Value {
    let monitors = crate::monitors::list();
    json!(
        { "monitors" : monitors, "active" : crate ::capture::active_monitor(), "shared" :
        crate ::capture::shared_monitors(), "focused" : crate ::monitors::focused_name(),
        }
    )
}
fn handle_update_config(state: &mut State, patch: crate::config::ConfigPatch) -> Response {
    let previous_monitor = state.config.capture.monitor.clone();
    if let Err(error) = state.config.apply_patch(&patch) {
        return Response::err(format!("{error:#}"));
    }
    if let Err(error) = state.config.save() {
        return Response::err(format!("no se pudo guardar config.toml: {error:#}"));
    }
    let wanted = state.config.capture.monitor.clone();
    let active = crate::capture::active_monitor();
    let needs_picker = !wanted.eq_ignore_ascii_case(&previous_monitor)
        && !wanted.eq_ignore_ascii_case("auto")
        && active
            .as_deref()
            .map(|active| !active.eq_ignore_ascii_case(&wanted))
            .unwrap_or(true);
    if needs_picker {
        state.recorder.forget_token();
    }
    state.recorder.config = state.config.clone();
    let hot_gains = if patch.audio_inputs.is_some() {
        crate::capture::set_audio_gains(&state.config)
    } else {
        0
    };
    let hotkeys_error = if patch.hotkeys.is_some() {
        state
            .shortcuts
            .as_ref()
            .and_then(|shortcuts| shortcuts.apply(&state.config.hotkeys).err())
            .map(|error| format!("{error:#}"))
    } else {
        None
    };
    Response::ok(json!(
        { "saved" : true, "restart" : patch.touches_capture(), "picker" :
        needs_picker, "gains" : hot_gains, "hotkeys_error" : hotkeys_error, }
    ))
}
fn handle_reset_capture(state: &mut State) -> Response {
    state.recorder.forget_token();
    let was_running = state.recorder.buffer_running();
    if was_running {
        let config = state.config.clone();
        thread::spawn(move || {
            crate::capture::stop();
            let recorder = Recorder::new(config);
            match recorder.start_buffer() {
                Ok(()) => log_daemon("captura: reiniciada tras olvidar el permiso"),
                Err(error) => log_daemon(&format!(
                    "captura: no se pudo reiniciar tras olvidar el permiso: {error:#}"
                )),
            }
        });
    }
    Response::ok(json!({ "reset" : true, "restart" : was_running }))
}
fn resolve_in_library(state: &State, path: &str) -> Result<std::path::PathBuf> {
    let canonical =
        std::fs::canonicalize(path).with_context(|| format!("no se encontró el archivo {path}"))?;
    let root = std::fs::canonicalize(state.library.root())
        .unwrap_or_else(|_| state.library.root().to_path_buf());
    if !canonical.starts_with(&root) {
        anyhow::bail!(
            "la ruta está fuera de la biblioteca de ClutchBox ({})",
            root.display()
        );
    }
    if !canonical.is_file() {
        anyhow::bail!("{} no es un archivo", canonical.display());
    }
    Ok(canonical)
}
fn handle_trim(
    state: &State,
    path: &str,
    start: f64,
    end: f64,
    precise: bool,
) -> Result<crate::library::Clip> {
    let source = resolve_in_library(state, path)?;
    let was_in_library = state.library.get(&source)?.is_some();
    let trimmed = crate::trim::trim(&source, start, end, precise)?;
    if !was_in_library {
        let _ = state.library.register(&source, None, None);
    }
    state.library.register(&trimmed, None, Some("edit"))
}
fn handle_share(
    state: &State,
    path: &str,
    service: Option<String>,
    expiry_hours: Option<u32>,
) -> Result<crate::share::UploadResult> {
    let device = resolve_in_library(state, path)?;
    let service = service.unwrap_or_else(|| state.config.share.service.clone());
    let expiry = expiry_hours.unwrap_or(state.config.share.expiry_hours);
    crate::share::share(&device, &service, expiry)
}
fn handle_stream(stream: UnixStream, state: Arc<Mutex<State>>) {
    let Ok(mut reader) = stream.try_clone().map(BufReader::new) else {
        return;
    };
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.is_empty() {
        return;
    }
    if line.len() > MAX_MESSAGE {
        let _ = write_response(stream, &Response::err("solicitud demasiado grande"));
        return;
    }
    let (response, quit) = match serde_json::from_str::<Request>(line.trim()) {
        Ok(Request::Share {
            path,
            service,
            expiry_hours,
        }) => {
            let prepared = {
                let guard = state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                resolve_in_library(&guard, &path).map(|device| {
                    let service = service.unwrap_or_else(|| guard.config.share.service.clone());
                    let expiry = expiry_hours.unwrap_or(guard.config.share.expiry_hours);
                    (device, service, expiry)
                })
            };
            match prepared {
                Ok((device, service, expiry)) => (
                    to_response(crate::share::share(&device, &service, expiry)),
                    false,
                ),
                Err(error) => (Response::err(format!("{error:#}")), false),
            }
        }
        Ok(request) => {
            let quit = matches!(request, Request::Quit);
            let mut guard = state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (handle_request(&mut guard, request), quit)
        }
        Err(error) => (Response::err(format!("solicitud inválida: {error}")), false),
    };
    let _ = write_response(stream, &response);
    if quit {
        SHUTTING_DOWN.store(true, Ordering::SeqCst);
        if let Ok(guard) = state.lock() {
            if let Some(shortcuts) = &guard.shortcuts {
                shortcuts.shutdown();
            }
        }
        crate::capture::stop();
        let _ = fs::remove_file(paths::ipc_socket());
        std::process::exit(0);
    }
}
fn log_daemon(message: &str) {
    use std::io::Write;
    let path = paths::daemon_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{stamp}] {message}");
    }
}
fn pactl(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("timeout")
        .args(["2", "pactl"])
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}
fn playing_sinks() -> Vec<String> {
    let Some(inputs) = pactl(&["list", "sink-inputs"]) else {
        return Vec::new();
    };
    let Some(sinks) = pactl(&["list", "short", "sinks"]) else {
        return Vec::new();
    };
    parse_playing_sinks(&inputs, &sinks)
}
struct CaptureStream {
    index: String,
    source: String,
    muted: bool,
    silent: bool,
    is_clutchbox: bool,
}
fn parse_capture_streams(outputs: &str) -> Vec<CaptureStream> {
    let mut streams = Vec::new();
    let mut index = String::new();
    let mut source = String::new();
    let mut muted = false;
    let mut silent = false;
    let mut is_clutchbox = false;
    let mut flush = |index: &str, source: &str, muted: bool, silent: bool, is_clutchbox: bool| {
        if index.is_empty() || source.is_empty() {
            return;
        }
        streams.push(CaptureStream {
            index: index.to_string(),
            source: source.to_string(),
            muted,
            silent,
            is_clutchbox,
        });
    };
    for line in outputs.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Source Output #") {
            flush(&index, &source, muted, silent, is_clutchbox);
            index = rest.trim().to_string();
            source.clear();
            muted = false;
            silent = false;
            is_clutchbox = false;
        } else if let Some(value) = line.strip_prefix("Source: ") {
            source = value.trim().to_string();
        } else if line == "Mute: yes" {
            muted = true;
        } else if line.starts_with("application.name = ")
            || line.starts_with("node.name = ")
            || line.starts_with("media.name = ")
        {
            is_clutchbox |= line.contains("\"clutchbox-daemon\"");
        } else if let Some(value) = line.strip_prefix("Volume:") {
            let all_zero = value
                .split('%')
                .filter_map(|part| part.rsplit('/').next())
                .filter_map(|number| number.trim().parse::<f64>().ok())
                .all(|percent| percent == 0.0);
            silent = all_zero && value.contains('%');
        }
    }
    flush(&index, &source, muted, silent, is_clutchbox);
    streams
}
fn monitor_source_name(device: &str) -> String {
    if device.ends_with(".monitor") {
        device.to_string()
    } else {
        format!("{device}.monitor")
    }
}
fn monitor_has_signal(device: &str) -> Option<bool> {
    let monitor = monitor_source_name(device);
    capture_has_signal(&monitor).or_else(|| {
        if monitor == device {
            None
        } else {
            capture_has_signal(device)
        }
    })
}
fn capture_has_signal(device: &str) -> Option<bool> {
    let output = std::process::Command::new("timeout")
        .args([
            "-s",
            "INT",
            "1",
            "parec",
            "-d",
            device,
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--latency-msec=100",
            "--raw",
        ])
        .output()
        .ok()?;
    if output.stdout.is_empty() {
        return None;
    }
    let mut peak: f32 = 0.0;
    for chunk in output.stdout.chunks_exact(4) {
        let value = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        peak = peak.max(value.abs());
    }
    Some(peak >= 1e-3)
}
/// Un motor sano entrega la mayoría de buffers con señal cuando el monitor
/// tiene audio; uno degradado sigue entregando buffers pero casi todos en
/// silencio, incluso intercalando ráfagas que reinician el contador de 25 s.
const SILENT_BUFFER_RATIO: f64 = 0.85;
const SILENT_WINDOW_MIN_BUFFERS: u64 = 300;

fn mostly_silent_buffers(buffers: u64, silent_buffers: u64) -> bool {
    buffers >= SILENT_WINDOW_MIN_BUFFERS
        && silent_buffers as f64 >= buffers as f64 * SILENT_BUFFER_RATIO
}

fn summarize_activity(activity: &[clutchbox_capture::engine::AudioActivity]) -> String {
    activity
        .iter()
        .map(|item| {
            format!(
                "{} mudo={:.0}s pico={:.5} buffers={} silenciosos={}",
                item.device, item.silent_seconds, item.peak, item.buffers, item.silent_buffers
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// El motor de captura de PipeWire se degrada con el tiempo: sigue entregando
/// buffers, pero con silencio, y `buffer off/on` no lo recupera. Solo un proceso
/// nuevo vuelve a engancharse al monitor con audio, así que el watchdog se
/// reemplaza a sí mismo con `exec` conservando los argumentos originales.
fn restart_daemon_process() -> ! {
    log_daemon("watcher: audio degradado sin recuperación en proceso; reiniciando el daemon");
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    crate::capture::stop();
    let _ = fs::remove_file(paths::ipc_socket());
    let error = match std::env::current_exe() {
        Ok(executable) => {
            let error = std::process::Command::new(executable)
                .args(std::env::args_os().skip(1))
                .exec();
            format!("{error}")
        }
        Err(error) => format!("no se pudo localizar el ejecutable: {error}"),
    };
    log_daemon(&format!(
        "watcher: no se pudo reiniciar el daemon ({error}); saliendo para que se relance"
    ));
    std::process::exit(1);
}
fn restore_capture_stream(device: &str) -> bool {
    let Some(sources) = pactl(&["list", "short", "sources"]) else {
        return false;
    };
    let Some(outputs) = pactl(&["list", "source-outputs"]) else {
        return false;
    };
    let monitor = monitor_source_name(device);
    let Some(source_id) = sources.lines().find_map(|line| {
        let mut columns = line.split('\t');
        let id = columns.next()?.trim();
        let name = columns.next()?.trim();
        (name == device || name == monitor).then(|| id.to_string())
    }) else {
        return false;
    };
    let mut fixed = false;
    for stream in parse_capture_streams(&outputs) {
        if !stream.is_clutchbox || stream.source != source_id {
            continue;
        }
        if stream.muted {
            pactl(&["set-source-output-mute", &stream.index, "0"]);
            fixed = true;
        }
        if stream.silent {
            pactl(&["set-source-output-volume", &stream.index, "100%"]);
            fixed = true;
        }
    }
    fixed
}
fn monitor_matches_sink(device: &str, sink: &str) -> bool {
    device == sink || device.strip_suffix(".monitor") == Some(sink)
}
fn parse_playing_sinks(inputs: &str, sinks: &str) -> Vec<String> {
    let names: Vec<(String, String)> = sinks
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let id = columns.next()?.trim().to_string();
            let name = columns.next()?.trim().to_string();
            Some((id, name))
        })
        .collect();
    let mut playing = Vec::new();
    let mut sink: Option<String> = None;
    let mut corked = false;
    let mut muted = false;
    let mut audible = true;
    let mut flush = |sink: &Option<String>, corked: bool, muted: bool, audible: bool| {
        if corked || muted || !audible {
            return;
        }
        if let Some(id) = sink {
            if let Some((_, name)) = names.iter().find(|(sink_id, _)| sink_id == id) {
                if !playing.contains(name) {
                    playing.push(name.clone());
                }
            }
        }
    };
    for line in inputs.lines() {
        let line = line.trim();
        if line.starts_with("Sink Input #") {
            flush(&sink, corked, muted, audible);
            sink = None;
            corked = false;
            muted = false;
            audible = true;
            continue;
        }
        if let Some(value) = line.strip_prefix("Sink: ") {
            sink = Some(value.trim().to_string());
        } else if line == "Corked: yes" {
            corked = true;
        } else if line == "Mute: yes" {
            muted = true;
        } else if let Some(value) = line.strip_prefix("Volume:") {
            let all_zero = value
                .split('%')
                .filter_map(|part| part.rsplit('/').next())
                .filter_map(|number| number.trim().parse::<f64>().ok())
                .all(|percent| percent == 0.0);
            if all_zero && value.contains('%') {
                audible = false;
            }
        }
    }
    flush(&sink, corked, muted, audible);
    playing
}
fn spawn_watcher(state: Arc<Mutex<State>>) {
    thread::spawn(move || {
        let mut previous_mode = String::new();
        let mut previous_game: Option<String> = None;
        let mut previous_backend = String::new();
        let mut previous_signature = crate::config::capture_signature(&Config::load());
        let mut previous_gains = crate::config::audio_gain_signature(&Config::load());
        let mut previous_monitor = Config::load().capture.monitor;
        let mut last_seen = Instant::now();
        let mut last_audio_watch: Option<Instant> = None;
        let mut last_audio_totals: HashMap<String, (u64, u64)> = HashMap::new();
        let mut bad_audio_windows = 0u32;
        let mut empty_playing_checks = 0u32;
        let mut monitor_signal_seen: Option<Instant> = None;
        let mut last_audio_heartbeat = Instant::now();
        let mut playing_since: Option<Instant> = None;
        loop {
            thread::sleep(Duration::from_secs(2));
            if SHUTTING_DOWN.load(Ordering::SeqCst) {
                return;
            }
            let config = Config::load();
            let mode = match config.behavior.buffer_mode.as_str() {
                "auto" | "manual" => config.behavior.buffer_mode.clone(),
                _ => "always".into(),
            };
            let backend = games::backend_label(&config);
            if backend != previous_backend {
                log_daemon(&format!("watcher: ventana activa vía {backend}"));
                previous_backend = backend;
            }
            let game = games::detect_game(&config).map(|game| game.name);
            let recorder = Recorder::new(config.clone());
            let running = recorder.buffer_running();
            let recording = recorder.recording_active();
            let grace = u64::from(config.behavior.game_grace_seconds.max(5));
            let mode_changed = mode != previous_mode;
            let mut start = false;
            let mut stop = false;
            match mode.as_str() {
                "auto" => {
                    if game.is_some() {
                        last_seen = Instant::now();
                        if !running && !recording && (previous_game.is_none() || mode_changed) {
                            start = true;
                        }
                    } else if running
                        && !recording
                        && (mode_changed || last_seen.elapsed().as_secs() >= grace)
                    {
                        stop = true;
                    }
                }
                "always" if mode_changed && !running && !recording => start = true,
                _ => {}
            }
            if start {
                match recorder.start_buffer() {
                    Ok(()) => log_daemon("watcher: buffer iniciado"),
                    Err(error) => {
                        let text = format!("{error:#}");
                        if !text.contains("iniciando") {
                            log_daemon(&format!("watcher: no se pudo iniciar el buffer: {text}"));
                        }
                    }
                }
            } else if stop {
                match recorder.stop_buffer() {
                    Ok(()) => log_daemon("watcher: buffer detenido (sin juego)"),
                    Err(error) => {
                        log_daemon(&format!("watcher: no se pudo detener el buffer: {error:#}"));
                    }
                }
            }
            if !start && !stop && recorder.buffer_running() && !recorder.recording_active() {
                let due = last_audio_watch.is_none_or(|at| at.elapsed() >= Duration::from_secs(15));
                if due {
                    last_audio_watch = Some(Instant::now());
                    let playing = playing_sinks();
                    if playing.is_empty() {
                        empty_playing_checks = empty_playing_checks.saturating_add(1);
                        if empty_playing_checks >= 4 {
                            playing_since = None;
                        }
                    } else {
                        empty_playing_checks = 0;
                        if playing_since.is_none() {
                            playing_since = Some(Instant::now());
                        }
                    }
                    let playing_seconds = playing_since
                        .map(|at| at.elapsed().as_secs_f64())
                        .unwrap_or(0.0);
                    let activity = crate::capture::audio_activity();
                    if std::env::var_os("CLUTCHBOX_DEBUG_AV").is_some() {
                        log_daemon(&format!(
                            "watcher: sonando {:?} desde hace {:.0}s; ramas [{}]",
                            playing,
                            playing_seconds,
                            summarize_activity(&activity)
                        ));
                    } else if !playing.is_empty()
                        && last_audio_heartbeat.elapsed() >= Duration::from_secs(300)
                    {
                        last_audio_heartbeat = Instant::now();
                        log_daemon(&format!(
                            "watcher: audio {:?} desde hace {:.0}s; ramas [{}]",
                            playing,
                            playing_seconds,
                            summarize_activity(&activity)
                        ));
                    }
                    let silence = |seconds: f64| seconds.min(playing_seconds);
                    let monitored = |device: &str| {
                        playing
                            .iter()
                            .any(|name| monitor_matches_sink(device, name))
                            || device == crate::capture::MIX_ACTIVITY_KEY
                    };
                    let watched: Vec<&clutchbox_capture::engine::AudioActivity> = {
                        let branches: Vec<_> = activity
                            .iter()
                            .filter(|item| {
                                item.device != crate::capture::MIX_ACTIVITY_KEY
                                    && monitored(&item.device)
                            })
                            .collect();
                        if branches.is_empty() {
                            activity
                                .iter()
                                .filter(|item| item.device == crate::capture::MIX_ACTIVITY_KEY)
                                .collect()
                        } else {
                            branches
                        }
                    };
                    let full_silent = if playing.is_empty() || playing_seconds < 20.0 {
                        None
                    } else {
                        watched
                            .iter()
                            .copied()
                            .find(|item| silence(item.silent_seconds) >= 25.0)
                    };
                    let mut mostly_silent: Vec<(&str, u64, u64, bool)> = Vec::new();
                    for item in &activity {
                        let previous = last_audio_totals
                            .insert(item.device.clone(), (item.buffers, item.silent_buffers));
                        let Some((old_buffers, old_silent)) = previous else {
                            continue;
                        };
                        if !watched.iter().any(|watched| watched.device == item.device)
                            || full_silent.is_some_and(|full| full.device == item.device)
                        {
                            continue;
                        }
                        let buffers = item.buffers.saturating_sub(old_buffers);
                        let silent_buffers = item.silent_buffers.saturating_sub(old_silent);
                        let frozen =
                            buffers == 0 && item.buffers > 0 && item.silent_seconds >= 15.0;
                        if frozen || mostly_silent_buffers(buffers, silent_buffers) {
                            mostly_silent.push((
                                item.device.as_str(),
                                buffers,
                                silent_buffers,
                                frozen,
                            ));
                        }
                    }
                    let suspect = mostly_silent
                        .iter()
                        .find(|(device, ..)| *device == crate::capture::MIX_ACTIVITY_KEY)
                        .or_else(|| mostly_silent.first())
                        .copied();
                    let cached_signal = monitor_signal_seen
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(45));
                    let probe_signal = |device: &str| -> Option<bool> {
                        if device == crate::capture::MIX_ACTIVITY_KEY {
                            playing.first().and_then(|sink| monitor_has_signal(sink))
                        } else {
                            monitor_has_signal(device)
                        }
                    };
                    let engine_age = crate::capture::engine_age_seconds().unwrap_or(0.0);
                    if engine_age < 60.0 {
                        bad_audio_windows = 0;
                    } else if let Some(item) = full_silent {
                        let restored = item.device != crate::capture::MIX_ACTIVITY_KEY
                            && restore_capture_stream(&item.device);
                        if restored {
                            log_daemon(
                                "watcher: la captura del monitor estaba muteada o a volumen 0; restaurada",
                            );
                            bad_audio_windows = 0;
                        } else {
                            let probed = probe_signal(&item.device);
                            if probed == Some(true) {
                                monitor_signal_seen = Some(Instant::now());
                            }
                            let has_signal = probed == Some(true) || cached_signal;
                            let fresh = crate::capture::audio_activity();
                            let recovered = fresh
                                .iter()
                                .find(|fresh| fresh.device == item.device)
                                .is_some_and(|fresh| fresh.silent_seconds < 25.0);
                            if has_signal && recovered {
                                log_daemon(
                                    "watcher: la rama recibió señal durante el sondeo; no se reinicia",
                                );
                                bad_audio_windows = 0;
                            } else if has_signal {
                                log_daemon(&format!(
                                    "watcher: \"{}\" lleva {:.0} s en silencio ({} buffers) con sonido activo; reiniciando el proceso",
                                    item.device,
                                    silence(item.silent_seconds),
                                    item.buffers
                                ));
                                restart_daemon_process();
                            } else {
                                bad_audio_windows = 0;
                            }
                        }
                    } else if !playing.is_empty() && playing_seconds >= 15.0 {
                        if let Some((device, buffers, silent_buffers, frozen)) = suspect {
                            let probed = probe_signal(device);
                            if probed == Some(true) {
                                monitor_signal_seen = Some(Instant::now());
                            }
                            let has_signal = probed == Some(true) || cached_signal;
                            if has_signal {
                                bad_audio_windows = bad_audio_windows.saturating_add(1);
                                let detail = if frozen {
                                    "no recibió buffers nuevos durante la ventana".to_string()
                                } else {
                                    format!(
                                        "capturó {silent_buffers}/{buffers} buffers en silencio"
                                    )
                                };
                                log_daemon(&format!(
                                    "watcher: \"{device}\" {detail} con sonido activo (aviso {bad_audio_windows}/2)"
                                ));
                                if bad_audio_windows >= 2 {
                                    restart_daemon_process();
                                }
                            } else {
                                bad_audio_windows = 0;
                            }
                        } else {
                            bad_audio_windows = 0;
                        }
                    } else {
                        bad_audio_windows = 0;
                    }
                }
            }
            let signature = crate::config::capture_signature(&config);
            if signature != previous_signature && !recorder.recording_active() {
                let running = recorder.buffer_running();
                let monitor_changed = !config
                    .capture
                    .monitor
                    .eq_ignore_ascii_case(&previous_monitor)
                    && !config.capture.monitor.eq_ignore_ascii_case("auto");
                if monitor_changed {
                    recorder.forget_token();
                    log_daemon("watcher: monitor cambiado, se volverá a pedir permiso al portal");
                }
                if running {
                    crate::capture::stop();
                    match recorder.start_buffer() {
                        Ok(()) => log_daemon("watcher: motor reiniciado con los nuevos ajustes"),
                        Err(error) => log_daemon(&format!(
                            "watcher: no se pudo reiniciar el motor: {error:#}"
                        )),
                    }
                }
                previous_signature = signature;
                previous_gains = crate::config::audio_gain_signature(&config);
                previous_monitor = config.capture.monitor.clone();
            }
            let gains = crate::config::audio_gain_signature(&config);
            if gains != previous_gains {
                if !recorder.recording_active() && recorder.buffer_running() {
                    let applied = crate::capture::set_audio_gains(&config);
                    if applied > 0 {
                        log_daemon(&format!(
                            "watcher: ganancia aplicada en caliente ({applied} dispositivos)"
                        ));
                    }
                }
                previous_gains = gains;
            }
            {
                let mut guard = state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.config = config.clone();
                guard.recorder.config = config.clone();
                if !guard.recorder.recording_active() {
                    let display = if guard.recorder.buffer_running() {
                        game.clone().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    guard.recorder.set_current_game(&display);
                }
            }
            previous_mode = mode;
            previous_game = game;
        }
    });
}
fn write_response(stream: UnixStream, response: &Response) -> Result<()> {
    let mut writer = BufWriter::new(stream);
    let text = serde_json::to_string(response)?;
    writeln!(writer, "{text}")?;
    writer.flush()?;
    Ok(())
}
pub fn run() -> Result<()> {
    crate::migrate::migrate_legacy_brand();
    paths::ensure_dirs()?;
    let socket = paths::ipc_socket();
    if socket.exists() {
        if UnixStream::connect(&socket).is_ok() {
            anyhow::bail!("el daemon de ClutchBox ya está en ejecución");
        }
        let _ = fs::remove_file(&socket);
    }
    let listener = UnixListener::bind(&socket)
        .with_context(|| format!("escuchando en {}", socket.display()))?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    let state = Arc::new(Mutex::new(State::new()?));
    let shortcuts = {
        let state = Arc::clone(&state);
        Shortcuts::start(move |action| spawn_shortcut_action(Arc::clone(&state), action))
    };
    if let Ok(mut guard) = state.lock() {
        guard.shortcuts = Some(shortcuts);
    }
    spawn_watcher(Arc::clone(&state));
    {
        let state = Arc::clone(&state);
        thread::spawn(move || {
            let mut failures = 0u32;
            loop {
                thread::sleep(std::time::Duration::from_secs(3));
                if SHUTTING_DOWN.load(Ordering::SeqCst) {
                    return;
                }
                let recorder = {
                    let guard = state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    Recorder::new(guard.config.clone())
                };
                if !recorder.desired_buffer() || recorder.buffer_running() {
                    failures = 0;
                    continue;
                }
                if recorder.config.behavior.buffer_mode == "auto"
                    && games::detect_game(&recorder.config).is_none()
                {
                    failures = 0;
                    continue;
                }
                if failures >= 3 {
                    continue;
                }
                let _ = fs::remove_file(paths::gsr_socket());
                match recorder.start_buffer() {
                    Ok(()) => {
                        failures = 0;
                        log_daemon("motor rearrancado por el supervisor");
                    }
                    Err(error) => {
                        let text = format!("{error:#}");
                        if text.contains("cancelado") || text.contains("no respondió") {
                            failures = 3;
                        } else {
                            failures += 1;
                        }
                        log_daemon(&format!("no se pudo rearrancar el motor: {text}"));
                    }
                }
            }
        });
    }
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let state = Arc::clone(&state);
                thread::spawn(move || handle_stream(stream, state));
            }
            Err(error) => eprintln!("clutchbox-daemon: conexión fallida: {error}"),
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playing_sinks_ignores_corked_muted_and_silent_streams() {
        let sinks = "\
55\tusb.analog-stereo\tPipeWire\ts16le 2ch 48000Hz\tRUNNING
54\thdmi-stereo-extra2\tPipeWire\ts32le 2ch 48000Hz\tIDLE
";
        let inputs = "\
Sink Input #1
\tSink: 55
\tCorked: no
\tMute: no
\tVolume: front-left: 65536 / 100% / 0,00 dB,   front-right: 65536 / 100% / 0,00 dB

Sink Input #2
\tSink: 55
\tCorked: no
\tMute: yes
\tVolume: front-left: 65536 / 100% / 0,00 dB,   front-right: 65536 / 100% / 0,00 dB

Sink Input #3
\tSink: 54
\tCorked: no
\tMute: no
\tVolume: front-left: 0 /   0% / -inf dB,   front-right: 0 /   0% / -inf dB

Sink Input #4
\tSink: 54
\tCorked: yes
\tMute: no
\tVolume: front-left: 65536 / 100% / 0,00 dB,   front-right: 65536 / 100% / 0,00 dB
";
        assert_eq!(
            parse_playing_sinks(inputs, sinks),
            vec!["usb.analog-stereo".to_string()]
        );
    }
    #[test]
    fn playing_sinks_maps_by_sink_id() {
        let sinks = "55\tusb.monitor\tPipeWire\ts16le 2ch 48000Hz\tRUNNING\n";
        let inputs = "\
Sink Input #9
\tSink: 55
\tCorked: no
\tMute: no
\tVolume: front-left: 65536 / 100% / 0,00 dB,   front-right: 65536 / 100% / 0,00 dB
";
        assert_eq!(parse_playing_sinks(inputs, sinks), vec!["usb.monitor"]);
    }
    #[test]
    fn monitor_source_name_appends_suffix_once() {
        assert_eq!(
            monitor_source_name("alsa_output.usb.analog-stereo"),
            "alsa_output.usb.analog-stereo.monitor"
        );
        assert_eq!(
            monitor_source_name("alsa_output.usb.analog-stereo.monitor"),
            "alsa_output.usb.analog-stereo.monitor"
        );
    }
    #[test]
    fn monitor_branch_matches_sink_with_or_without_suffix() {
        let sink = "alsa_output.usb.analog-stereo";
        assert!(monitor_matches_sink(sink, sink));
        assert!(monitor_matches_sink(
            "alsa_output.usb.analog-stereo.monitor",
            sink
        ));
        assert!(!monitor_matches_sink("alsa_input.usb.mono-fallback", sink));
        assert!(!monitor_matches_sink("otra_salida", sink));
    }
    #[test]
    fn mostly_silent_buffers_detects_degraded_capture() {
        assert!(mostly_silent_buffers(750, 700));
        assert!(mostly_silent_buffers(750, 750));
        assert!(mostly_silent_buffers(300, 255));
        assert!(!mostly_silent_buffers(750, 600));
        assert!(!mostly_silent_buffers(750, 0));
        assert!(!mostly_silent_buffers(299, 299));
        assert!(!mostly_silent_buffers(0, 0));
    }
    #[test]
    fn capture_streams_detect_mute_and_zero_volume() {
        let outputs = "\
Source Output #76
	Source: 56
	Mute: yes
	Volume: mono: 65536 / 100% / 0,00 dB
		application.name = \"clutchbox-daemon\"

Source Output #80
	Source: 55
	Mute: no
	Volume: front-left: 0 /   0% / -inf dB,   front-right: 0 /   0% / -inf dB
		application.name = \"clutchbox-daemon\"

Source Output #81
	Source: 55
	Mute: yes
	Volume: front-left: 65536 / 100% / 0,00 dB
		application.name = \"otra-app\"

Source Output #82
	Source: 54
	Mute: no
	Volume: mono: 65536 / 100% / 0,00 dB
		node.name = \"clutchbox-daemon\"
";
        let streams = parse_capture_streams(outputs);
        assert_eq!(streams.len(), 4);
        assert!(streams[0].muted && !streams[0].silent && streams[0].is_clutchbox);
        assert!(!streams[1].muted && streams[1].silent && streams[1].is_clutchbox);
        assert!(streams[2].muted && !streams[2].silent && !streams[2].is_clutchbox);
        assert!(streams[3].is_clutchbox);
    }
}
