#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use base64::Engine;
use clutchbox_core::config::{Config, ConfigPatch};
use clutchbox_core::i18n;
use clutchbox_core::ipc::{self, Action, Request};
use clutchbox_core::library::Clip;
use clutchbox_core::paths;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder,
};
static QUITTING: AtomicBool = AtomicBool::new(false);
struct TrayMenu {
    status: MenuItem<tauri::Wry>,
    open: MenuItem<tauri::Wry>,
    clip: MenuItem<tauri::Wry>,
    record: MenuItem<tauri::Wry>,
    buffer: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}
fn language() -> String {
    Config::load().ui.language
}
#[derive(Serialize)]
struct PathsInfo {
    config: String,
    library: String,
    engine_log: String,
}
#[derive(Serialize)]
struct Snapshot {
    status: Value,
    clips: Vec<Clip>,
    config: Config,
    paths: PathsInfo,
    monitors: Value,
    audio: Vec<clutchbox_core::audio::AudioSource>,
    hotkeys: Value,
}
fn call(request: Request) -> Result<Value, String> {
    ipc::ensure_daemon().map_err(|error| format!("{error:#}"))?;
    let response = ipc::send(&request).map_err(|error| format!("{error:#}"))?;
    if !response.ok {
        return Err(response
            .error
            .unwrap_or_else(|| "error desconocido del daemon".into()));
    }
    Ok(response.data.unwrap_or(Value::Null))
}
fn parse_action(value: &str) -> Result<Action, String> {
    match value.trim().to_lowercase().as_str() {
        "on" | "start" => Ok(Action::On),
        "off" | "stop" => Ok(Action::Off),
        "toggle" => Ok(Action::Toggle),
        "status" => Ok(Action::Status),
        other => Err(format!("acción desconocida: {other}")),
    }
}
fn notify(title: &str, body: &str) {
    let summary = title.to_string();
    let message = body.to_string();
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new()
            .appname("ClutchBox")
            .icon("clutchbox")
            .summary(&summary)
            .body(&message)
            .timeout(notify_rust::Timeout::Milliseconds(3500))
            .show();
    });
}
fn clip_from(value: Value) -> Result<Clip, String> {
    serde_json::from_value(value).map_err(|error| format!("respuesta inválida: {error}"))
}
fn ensure_within_library(path: &str) -> Result<PathBuf, String> {
    let canonical =
        std::fs::canonicalize(path).map_err(|_| format!("no se encontró el archivo {path}"))?;
    if !canonical.is_file() {
        return Err(format!("{} no es un archivo", canonical.display()));
    }
    Ok(canonical)
}
#[tauri::command]
fn snapshot() -> Result<Snapshot, String> {
    let status = call(Request::Status)?;
    let clips: Vec<Clip> = serde_json::from_value(call(Request::List { limit: Some(500) })?)
        .map_err(|error| format!("lista inválida: {error}"))?;
    let config = Config::load();
    let monitors = call(Request::Monitors).unwrap_or(Value::Null);
    let audio = clutchbox_core::audio::sources();
    let hotkeys = call(Request::Hotkeys).unwrap_or(Value::Null);
    Ok(Snapshot {
        status,
        clips,
        paths: PathsInfo {
            config: paths::config_path().display().to_string(),
            library: config.library_dir().display().to_string(),
            engine_log: if config.capture.engine == "gsr" {
                paths::log_path()
            } else {
                paths::daemon_log_path()
            }
            .display()
            .to_string(),
        },
        config,
        monitors,
        audio,
        hotkeys,
    })
}
#[tauri::command]
fn scan_library() -> Result<Vec<Clip>, String> {
    serde_json::from_value(call(Request::Scan)?).map_err(|error| format!("lista inválida: {error}"))
}
#[tauri::command]
fn save_clip(seconds: Option<u32>) -> Result<Clip, String> {
    let clip = clip_from(call(Request::Clip {
        seconds,
        notify: Some(false),
    })?)?;
    let text = i18n::strings(&language());
    notify(
        text.clip_saved,
        &format!("{} · {}", clip.title(), clip.duration_text()),
    );
    Ok(clip)
}
#[tauri::command]
fn buffer_action(action: String) -> Result<Value, String> {
    let action = parse_action(&action)?;
    let data = call(Request::Buffer { action })?;
    let active = data.get("buffer").and_then(Value::as_bool).unwrap_or(false);
    let text = i18n::strings(&language());
    notify(
        "ClutchBox",
        if active {
            text.buffer_on
        } else {
            text.buffer_off
        },
    );
    Ok(data)
}
#[tauri::command]
fn record_action(action: String) -> Result<Value, String> {
    let parsed = parse_action(&action)?;
    let data = call(Request::Record { action: parsed })?;
    let text = i18n::strings(&language());
    if data.get("clip").is_some() {
        if let Ok(clip) = serde_json::from_value::<Clip>(data["clip"].clone()) {
            notify(
                text.session_saved,
                &format!("{} · {}", clip.title(), clip.duration_text()),
            );
        }
    } else if data.get("recording").and_then(Value::as_bool) == Some(true) {
        let game = data
            .get("game")
            .and_then(Value::as_str)
            .filter(|game| !game.is_empty())
            .unwrap_or(text.desktop);
        notify(
            text.recording,
            &text.session_started.replace("{game}", game),
        );
    }
    Ok(data)
}
#[tauri::command]
fn trim_clip(path: String, start: f64, end: f64, precise: bool) -> Result<Clip, String> {
    let clip = clip_from(call(Request::Trim {
        path,
        start,
        end,
        precise,
    })?)?;
    notify(
        i18n::strings(&language()).trim_ready,
        &format!("{} · {}", clip.title(), clip.duration_text()),
    );
    Ok(clip)
}
#[tauri::command]
async fn trim_preview(path: String) -> Result<tauri::ipc::Response, String> {
    let target = ensure_within_library(&path)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || preview_bytes(&target))
        .await
        .map_err(|error| error.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}
fn preview_bytes(target: &Path) -> Result<Vec<u8>, String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let metadata = std::fs::metadata(target).map_err(|error| error.to_string())?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|time| time.as_secs())
        .unwrap_or(0);
    let mut hasher = DefaultHasher::new();
    target.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    modified.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    let dir = paths::preview_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let output = dir.join(format!("{key}.mp4"));
    let valid = std::fs::metadata(&output)
        .map(|meta| meta.len() > 1024)
        .unwrap_or(false);
    if !valid {
        let _ = std::fs::remove_file(&output);
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(target)
            .args([
                "-t",
                "180",
                "-vf",
                "scale=-2:360",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "33",
                "-c:a",
                "aac",
                "-b:a",
                "64k",
                "-movflags",
                "+faststart",
            ])
            .arg(&output)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("no se pudo ejecutar ffmpeg: {error}"))?;
        if !status.status.success() {
            let detail = String::from_utf8_lossy(&status.stderr);
            return Err(format!(
                "ffmpeg no pudo generar la vista previa: {}",
                detail.trim()
            ));
        }
    }
    std::fs::read(&output).map_err(|error| error.to_string())
}
#[tauri::command]
fn delete_clip(path: String, trash: Option<bool>) -> Result<Value, String> {
    let target = ensure_within_library(&path)?;
    call(Request::Delete {
        path: target.to_string_lossy().to_string(),
        trash,
    })
}
#[tauri::command]
fn set_favorite(path: String, favorite: bool) -> Result<Clip, String> {
    let target = ensure_within_library(&path)?;
    clip_from(call(Request::Favorite {
        path: target.to_string_lossy().to_string(),
        favorite,
    })?)
}
#[tauri::command]
fn rename_clip(path: String, name: String) -> Result<Clip, String> {
    let target = ensure_within_library(&path)?;
    clip_from(call(Request::Rename {
        path: target.to_string_lossy().to_string(),
        name,
    })?)
}
#[tauri::command]
async fn share_clip(
    path: String,
    service: Option<String>,
    expiry: Option<u32>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        call(Request::Share {
            path,
            service,
            expiry_hours: expiry,
        })
    })
    .await
    .map_err(|error| format!("la subida se interrumpió: {error}"))?
}
#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    let target = ensure_within_library(&path)?;
    Command::new("xdg-open")
        .arg(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("no se pudo abrir el archivo: {error}"))?;
    Ok(())
}
#[tauri::command]
fn thumbnail(path: String) -> Option<String> {
    let thumb = Path::new(&path);
    let data = std::fs::read(thumb).ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    Some(format!("data:image/jpeg;base64,{encoded}"))
}
#[tauri::command]
fn test_audio(id: String) -> Result<clutchbox_core::audio::AudioTest, String> {
    clutchbox_core::audio::test(&id, 3).map_err(|error| format!("{error:#}"))
}
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let parsed: tauri::Url = url
        .parse()
        .map_err(|error| format!("URL inválida: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("solo se pueden abrir enlaces http(s)".into());
    }
    Command::new("xdg-open")
        .arg(parsed.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("no se pudo abrir el enlace: {error}"))?;
    Ok(())
}
#[tauri::command]
fn open_config() -> Result<(), String> {
    let config = Config::load();
    if !paths::config_path().exists() {
        config
            .save()
            .map_err(|error| format!("no se pudo crear config.toml: {error}"))?;
    }
    Command::new("xdg-open")
        .arg(paths::config_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("no se pudo abrir config.toml: {error}"))?;
    Ok(())
}
#[tauri::command]
fn open_folder() -> Result<(), String> {
    let config = Config::load();
    let dir = config.library_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Command::new("xdg-open")
        .arg(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("no se pudo abrir la carpeta: {error}"))?;
    Ok(())
}
#[tauri::command]
fn open_community(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("community") {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let url: tauri::Url = "https://medal.tv/"
        .parse()
        .map_err(|error| format!("URL inválida: {error}"))?;
    WebviewWindowBuilder::new(&app, "community", WebviewUrl::External(url))
        .title(i18n::strings(&language()).community_title)
        .inner_size(1200.0, 840.0)
        .min_inner_size(900.0, 600.0)
        .build()
        .map_err(|error| format!("no se pudo abrir la comunidad: {error}"))?;
    Ok(())
}
#[tauri::command]
fn set_buffer_mode(mode: String) -> Result<Config, String> {
    if !matches!(mode.as_str(), "always" | "auto" | "manual") {
        return Err(format!("modo de buffer desconocido: {mode}"));
    }
    let mut config = Config::load();
    config.behavior.buffer_mode = mode;
    config
        .save()
        .map_err(|error| format!("no se pudo guardar config.toml: {error:#}"))?;
    Ok(config)
}
#[tauri::command]
fn set_language(language: String) -> Result<Config, String> {
    let mut config = Config::load();
    let patch = ConfigPatch {
        language: Some(language),
        ..Default::default()
    };
    config
        .apply_patch(&patch)
        .map_err(|error| format!("{error:#}"))?;
    config
        .save()
        .map_err(|error| format!("no se pudo guardar config.toml: {error:#}"))?;
    Ok(config)
}
#[tauri::command]
fn monitors() -> Result<Value, String> {
    call(Request::Monitors)
}
#[tauri::command]
fn save_settings(patch: ConfigPatch) -> Result<Value, String> {
    let data = call(Request::UpdateConfig {
        patch: Box::new(patch),
    })?;
    let picker = data
        .get("picker")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let hotkeys_error = data
        .get("hotkeys_error")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    Ok(
        serde_json::json!({ "config" : Config::load(), "picker" : picker,
    "hotkeys_error" : hotkeys_error }),
    )
}
#[tauri::command]
fn reset_capture() -> Result<Value, String> {
    call(Request::ResetCapture)
}
#[tauri::command]
fn quit_app(app: AppHandle) {
    quit_app_fully(&app);
}
fn quit_daemon() {
    let _ = ipc::send(&Request::Quit);
}
fn quit_app_fully(app: &AppHandle) {
    QUITTING.store(true, Ordering::SeqCst);
    quit_daemon();
    app.exit(0);
}
/// Cierra la ventana y releva la UI por un proceso en modo bandeja.
///
/// Destruir la ventana no libera los procesos WebKit (el *process pool* los
/// conserva tras el primer uso: ~240 MB entre WebKitWebProcess y
/// WebKitNetworkProcess). Reemplazamos el proceso entero por
/// `clutchbox-ui --background`, que sólo monta la bandeja. El daemon (captura,
/// atajos globales) es independiente y sigue funcionando; al abrir desde la
/// bandeja se crea una ventana nueva. El pequeño retraso se hace dentro del
/// proceso nuevo (variable `CLUTCHBOX_HANDOFF_DELAY_MS`) para no dejar un `sh`
/// intermedio visible.
fn restart_in_background() -> bool {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("clutchbox-ui"));
    Command::new("setsid")
        .arg(&exe)
        .arg("--background")
        .env("CLUTCHBOX_HANDOFF_DELAY_MS", "1500")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}
fn create_main_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("ClutchBox")
        .inner_size(1120.0, 760.0)
        .min_inner_size(920.0, 620.0)
        .theme(Some(tauri::Theme::Dark))
        .background_color(tauri::window::Color(11, 11, 15, 255))
        .center()
        .build()
}
fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    if let Ok(window) = create_main_window(app) {
        let _ = window.show();
        let _ = window.set_focus();
    }
}
fn tray_request(app: &AppHandle, request: Request) {
    let app = app.clone();
    std::thread::spawn(move || {
        match call(request) {
            Ok(value) => {
                if let Ok(clip) = serde_json::from_value::<Clip>(value.clone()) {
                    notify(
                        i18n::strings(&language()).clip_saved,
                        &format!("{} · {}", clip.title(), clip.duration_text()),
                    );
                }
            }
            Err(error) => notify("ClutchBox", &error),
        }
        let _ = &app;
    });
}
fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let text = i18n::strings(&language());
    let status = MenuItem::with_id(app, "status", text.status_off, false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", text.tray_open, true, None::<&str>)?;
    let clip = MenuItem::with_id(app, "clip", text.tray_save_clip, true, None::<&str>)?;
    let record = MenuItem::with_id(app, "record", text.tray_record, true, None::<&str>)?;
    let buffer = MenuItem::with_id(app, "buffer", text.tray_buffer_on, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", text.tray_quit, true, None::<&str>)?;
    app.manage(TrayMenu {
        status: status.clone(),
        open: open.clone(),
        clip: clip.clone(),
        record: record.clone(),
        buffer: buffer.clone(),
        quit: quit.clone(),
    });
    let menu = Menu::with_items(app, &[&status, &open, &clip, &record, &buffer, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("ClutchBox")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "clip" => tray_request(
                app,
                Request::Clip {
                    seconds: None,
                    notify: Some(false),
                },
            ),
            "record" => tray_request(
                app,
                Request::Record {
                    action: Action::Toggle,
                },
            ),
            "buffer" => tray_request(
                app,
                Request::Buffer {
                    action: Action::Toggle,
                },
            ),
            "quit" => quit_app_fully(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}
fn spawn_tray_status(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if QUITTING.load(Ordering::SeqCst) {
            return;
        }
        let Some(tray) = app.tray_by_id("main") else {
            continue;
        };
        let data = ipc::send(&Request::Status)
            .ok()
            .and_then(|response| response.data);
        let (recording, buffer, game) = match &data {
            Some(value) => (
                value
                    .get("recording")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                value
                    .get("buffer")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                value
                    .get("game")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            None => (false, false, String::new()),
        };
        let text = i18n::strings(&language());
        let source = if game.is_empty() {
            text.desktop.to_string()
        } else {
            game
        };
        let tooltip = if recording {
            text.tip_recording.replace("{source}", &source)
        } else if buffer {
            text.tip_buffer.replace("{source}", &source)
        } else if data.is_some() {
            text.tip_off.to_string()
        } else {
            text.tip_offline.to_string()
        };
        let _ = tray.set_tooltip(Some(&tooltip));
        let status_text = if recording {
            text.status_recording.replace("{source}", &source)
        } else if buffer {
            text.status_buffer.replace("{source}", &source)
        } else if data.is_some() {
            text.status_off.to_string()
        } else {
            text.status_offline.to_string()
        };
        let menu = app.state::<TrayMenu>();
        let _ = menu.status.set_text(&status_text);
        let _ = menu.open.set_text(text.tray_open);
        let _ = menu.clip.set_text(text.tray_save_clip);
        let _ = menu.record.set_text(if recording {
            text.tray_stop_record
        } else {
            text.tray_record
        });
        let _ = menu.buffer.set_text(if buffer {
            text.tray_buffer_off
        } else {
            text.tray_buffer_on
        });
        let _ = menu.quit.set_text(text.tray_quit);
    });
}
fn auto_buffer() {
    let config = Config::load();
    if config.behavior.buffer_mode != "always" {
        return;
    }
    if !config.behavior.auto_buffer {
        return;
    }
    std::thread::spawn(|| {
        if ipc::ensure_daemon().is_err() {
            return;
        }
        let running = ipc::send(&Request::Status)
            .ok()
            .and_then(|response| {
                response
                    .data
                    .and_then(|data| data.get("buffer").and_then(Value::as_bool))
            })
            .unwrap_or(false);
        if !running {
            let _ = ipc::send(&Request::Buffer { action: Action::On });
        }
    });
}
fn main() {
    // Relevo al cerrar la ventana: esperar a que el proceso anterior libere el
    // nombre de instancia única antes de montar la bandeja.
    if let Some(ms) = std::env::var("CLUTCHBOX_HANDOFF_DELAY_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms.min(5_000)));
    }
    clutchbox_core::migrate::migrate_legacy_brand();
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|arg| arg == "--community") {
                let _ = open_community(app.clone());
            } else if !argv.iter().any(|arg| arg == "--background") {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            scan_library,
            save_clip,
            buffer_action,
            record_action,
            trim_clip,
            trim_preview,
            delete_clip,
            set_favorite,
            rename_clip,
            share_clip,
            open_path,
            thumbnail,
            test_audio,
            open_url,
            open_config,
            open_folder,
            open_community,
            set_buffer_mode,
            set_language,
            monitors,
            save_settings,
            reset_capture,
            quit_app
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            build_tray(&handle)?;
            spawn_tray_status(handle.clone());
            let background = std::env::args().any(|arg| arg == "--background");
            if std::env::args().any(|arg| arg == "--community") {
                let _ = open_community(handle.clone());
            } else if !background {
                let _ = create_main_window(&handle);
            }
            auto_buffer();
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if Config::load().behavior.close_to_tray {
                    // Destruir sólo la ventana deja vivos los procesos WebKit;
                    // relevamos el proceso por la variante sin WebKit.
                    if restart_in_background() {
                        QUITTING.store(true, Ordering::SeqCst);
                        window.app_handle().exit(0);
                    } else {
                        let _ = window.destroy();
                    }
                } else {
                    quit_app_fully(window.app_handle());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error al iniciar ClutchBox")
        .run(|_app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                if !QUITTING.load(Ordering::SeqCst) {
                    api.prevent_exit();
                }
            }
        });
}
