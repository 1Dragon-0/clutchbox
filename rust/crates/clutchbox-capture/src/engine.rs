use crate::mux::ClipWriter;
use crate::portal::PortalSession;
use crate::ring::{Packet, Ring, Snapshot};
use anyhow::{Context, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Portal,
    Test,
}
#[derive(Debug, Clone)]
pub struct AudioInputSetting {
    pub id: String,
    pub gain_db: f64,
}
#[derive(Debug, Clone)]
pub struct CaptureSettings {
    pub fps: u32,
    pub resolution: Option<(u32, u32)>,
    pub bitrate_kbps: u32,
    pub buffer_seconds: u32,
    pub buffer_storage: String,
    pub buffer_dir: PathBuf,
    pub cursor: bool,
    pub audio: String,
    pub audio_inputs: Vec<AudioInputSetting>,
    pub audio_explicit: bool,
    pub restore_token: Option<String>,
    pub source: Source,
    pub monitor_name: Option<String>,
    pub monitor_position: Option<(i32, i32)>,
    pub monitor_size: Option<(u32, u32)>,
}
impl Default for CaptureSettings {
    fn default() -> Self {
        Self {
            fps: 60,
            resolution: None,
            bitrate_kbps: 25_000,
            buffer_seconds: 60,
            buffer_storage: "ram".into(),
            buffer_dir: std::env::temp_dir().join("clutchbox-ring"),
            cursor: true,
            audio: "desktop".into(),
            audio_inputs: Vec::new(),
            audio_explicit: false,
            restore_token: None,
            source: Source::Portal,
            monitor_name: None,
            monitor_position: None,
            monitor_size: None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Video,
    Audio,
}
struct VideoClockCorrection {
    corr_ns: f64,
    target_ns: f64,
    last_pts_ns: Option<i64>,
    last_now_ns: Option<i64>,
    last_lag_ns: Option<i64>,
    stable_frames: u32,
}
impl VideoClockCorrection {
    const TARGET_LAG_NS: f64 = -80_000_000.0;
    const TARGET_MIN_NS: f64 = -600_000_000.0;
    const TARGET_MAX_NS: f64 = 0.0;
    const TARGET_GAIN: f64 = 1.0 / 64.0;
    const SLOW_GAIN: f64 = 1.0 / 1024.0;
    const FAST_GAIN: f64 = 1.0 / 32.0;
    const MAX_STEP_NS: f64 = 50_000_000.0;
    const FAST_THRESHOLD_NS: f64 = 50_000_000.0;
    const LAG_JUMP_NS: i64 = 8_000_000;
    fn new() -> Self {
        Self {
            corr_ns: 0.0,
            target_ns: Self::TARGET_LAG_NS,
            last_pts_ns: None,
            last_now_ns: None,
            last_lag_ns: None,
            stable_frames: 0,
        }
    }
    fn set_target_ns(&mut self, lag_ns: i64) {
        let wanted = (lag_ns as f64).clamp(Self::TARGET_MIN_NS, Self::TARGET_MAX_NS);
        self.target_ns += (wanted - self.target_ns) * Self::TARGET_GAIN;
    }
    fn update(&mut self, now_ns: i64, pts_ns: i64) -> i64 {
        let lag = pts_ns - now_ns;
        let pts_step = self.last_pts_ns.map(|last| pts_ns - last);
        let now_step = self.last_now_ns.map(|last| now_ns - last);
        let lag_step = self.last_lag_ns.map(|last| lag - last);
        self.last_pts_ns = Some(pts_ns);
        self.last_now_ns = Some(now_ns);
        self.last_lag_ns = Some(lag);
        let recovering = lag_step.is_some_and(|step| step > Self::LAG_JUMP_NS)
            || matches!(
                (pts_step, now_step), (Some(pts), Some(now)) if now > 5_000_000 && pts *
                2 > now * 3
            );
        let stalled = lag_step.is_some_and(|step| step < -Self::LAG_JUMP_NS)
            || (pts_step == Some(0) && now_step.is_some_and(|step| step > 50_000_000));
        if recovering || stalled {
            self.stable_frames = 0;
            return self.corr_ns.round() as i64;
        }
        self.stable_frames = self.stable_frames.saturating_add(1);
        let residual = (lag as f64 + self.corr_ns) - self.target_ns;
        let gain = if residual.abs() > Self::FAST_THRESHOLD_NS && self.stable_frames >= 60 {
            Self::FAST_GAIN
        } else {
            Self::SLOW_GAIN
        };
        let step = (-residual * gain).clamp(-Self::MAX_STEP_NS, Self::MAX_STEP_NS);
        self.corr_ns += step;
        self.corr_ns = self.corr_ns.max(-(pts_ns as f64));
        self.corr_ns.round() as i64
    }
}
fn pipeline_now_ns(sink: &AppSink) -> Option<i64> {
    sink.clock()
        .map(|clock| clock.time())
        .zip(sink.base_time())
        .map(|(now, base)| now.saturating_sub(base))
        .map(|time| time.nseconds() as i64)
}
fn shift_time(time: gst::ClockTime, delta_ns: i64) -> gst::ClockTime {
    gst::ClockTime::from_nseconds((time.nseconds() as i64 + delta_ns).max(0) as u64)
}
type RecorderSlot = Arc<Mutex<Option<ClipWriter>>>;
#[derive(Clone, Copy, Default)]
struct BranchActivity {
    peak: f32,
    last_signal_ms: u64,
    buffers: u64,
    silent_buffers: u64,
}
#[derive(Debug, Clone)]
pub struct AudioActivity {
    pub device: String,
    pub peak: f32,
    pub silent_seconds: f64,
    pub buffers: u64,
    pub silent_buffers: u64,
}
pub struct CaptureEngine {
    pipeline: gst::Pipeline,
    ring: Arc<Mutex<Ring>>,
    recorder: RecorderSlot,
    portal: Option<PortalSession>,
    portal_fd: Option<std::os::fd::OwnedFd>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    encoder: String,
    restore_token: Option<String>,
    failed: Arc<AtomicBool>,
    activity: Arc<Mutex<HashMap<String, BranchActivity>>>,
    started: Instant,
    streams: Vec<crate::portal::StreamGeometry>,
    geometry: Option<crate::portal::StreamGeometry>,
}
fn audio_branch(settings: &CaptureSettings) -> Option<String> {
    let tail = "audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=2 ! \
                rglimiter ! avenc_aac bitrate=160000 ! aacparse ! \
                appsink name=asink sync=false max-buffers=0 drop=false";
    if settings.audio == "custom" && settings.audio_inputs.is_empty() {
        eprintln!("clutchbox-capture: audio personalizado sin dispositivos: no se captura audio");
        return None;
    }
    if settings.audio_explicit {
        if settings.audio_inputs.is_empty() {
            return None;
        }
        let available = all_source_names();
        let inputs: Vec<&AudioInputSetting> = settings
            .audio_inputs
            .iter()
            .filter(|input| {
                input.id.starts_with('@')
                    || available
                        .as_ref()
                        .map(|names| names.iter().any(|name| name == &input.id))
                        .unwrap_or(true)
            })
            .collect();
        if inputs.is_empty() {
            eprintln!(
                "clutchbox-capture: ninguno de los dispositivos de audio configurados está disponible"
            );
            return None;
        }
        if inputs.len() != settings.audio_inputs.len() {
            let missing: Vec<&str> = settings
                .audio_inputs
                .iter()
                .filter(|input| !inputs.iter().any(|kept| kept.id == input.id))
                .map(|input| input.id.as_str())
                .collect();
            eprintln!(
                "clutchbox-capture: se ignoran dispositivos de audio que ya no existen: {}",
                missing.join(", ")
            );
        }
        return Some(mix_inputs(&inputs, tail));
    }
    match settings.audio.as_str() {
        "none" => {
            eprintln!("clutchbox-capture: audio desactivado");
            None
        }
        "mic" => {
            eprintln!(
                "clutchbox-capture: audio micrófono (@DEFAULT_SOURCE@) {:+.0} dB",
                PRESET_MIC_GAIN_DB
            );
            Some(format!(
                "{} ! {tail}",
                mic_branch("@DEFAULT_SOURCE@", PRESET_MIC_GAIN_DB)
            ))
        }
        "both" => {
            let desktop = desktop_sources();
            eprintln!(
                "clutchbox-capture: audio escritorio ({} monitores) + micrófono {:+.0} dB",
                desktop.len(),
                PRESET_MIC_GAIN_DB
            );
            Some(mix_branch(&desktop, Some("@DEFAULT_SOURCE@"), tail))
        }
        other => {
            let desktop = desktop_sources();
            eprintln!(
                "clutchbox-capture: audio escritorio ({} monitores) [{other}]",
                desktop.len()
            );
            if desktop.len() == 1 {
                Some(format!("{} ! {tail}", monitor_branch(&desktop[0], 0.0)))
            } else {
                Some(mix_branch(&desktop, None, tail))
            }
        }
    }
}
fn db_to_linear(db: f64) -> f64 {
    10f64.powf(db.clamp(-60.0, 30.0) / 20.0).clamp(0.0, 10.0)
}
/// Espera máxima del mezclador por una rama retrasada. Cada rama lleva una
/// cola de 200 ms y el monitor pide 100 ms de bloques a PipeWire, así que el
/// margen tiene que superar esa suma; si no, `audiomixer` adelanta su offset y
/// descarta para siempre los buffers que llegan detrás (silencio permanente).
const AUDIO_MIX_LATENCY: u64 = 1_000_000_000;
/// Buffering que se pide a PipeWire para la captura del monitor. Sin esto el
/// nodo entrega bloques del tamaño del quantum del altavoz (5,3 ms); con la CPU
/// cargada el hilo no los drena a tiempo, PipeWire descarta audio y el mezclador
/// se queda casi en silencio. 4800/48000 = 100 ms de bloques.
const AUDIO_PW_LATENCY: &str = "4800/48000";
static AUDIO_SRC_COUNTER: AtomicU64 = AtomicU64::new(0);
fn audio_source_name() -> String {
    format!("asrc{}", AUDIO_SRC_COUNTER.fetch_add(1, Ordering::Relaxed))
}
fn pulse_src(device: &str) -> String {
    let target = if device.starts_with('@') {
        String::new()
    } else {
        format!(" device=\"{device}\"")
    };
    format!(
        "pulsesrc name={} do-timestamp=true \
         buffer-time=400000 latency-time=20000{target}",
        audio_source_name()
    )
}
fn default_sink() -> Option<String> {
    Command::new("timeout")
        .args(["2", "pactl", "get-default-sink"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|sink| !sink.is_empty())
}
fn pulse_default_monitor() -> String {
    default_sink()
        .map(|sink| pulse_src(&format!("{sink}.monitor")))
        .unwrap_or_else(pipewire_default_monitor)
}
fn pipewire_monitor(sink: &str) -> String {
    let sink = sink.strip_suffix(".monitor").unwrap_or(sink);
    format!(
        "pipewiresrc name={} target-object=\"{sink}\" \
         stream-properties=\"props,stream.capture.sink=true,node.latency=(string){AUDIO_PW_LATENCY}\"",
        audio_source_name()
    )
}
fn pipewire_default_monitor() -> String {
    default_sink().map_or_else(|| "pipewiresrc".to_string(), |sink| pipewire_monitor(&sink))
}
/// ¿Capturamos audio por el servidor Pulse de PipeWire?
///
/// `pipewiresrc` habla con la gráfica directamente pero entrega bloques del
/// quantum del sink (unos 5 ms) que bajo carga se pierden o llegan tarde, y
/// `audiomixer` acaba dejando silencios largos aunque subamos su latencia.
/// `pulsesrc` contra `pipewire-pulse` sigue usando el reloj de PipeWire (el
/// pipeline pasa a `GstPulseSrcClock`, compartido con el vídeo) pero el
/// servidor guarda 400 ms de audio, así que no se pierde nada. Sólo se usa el
/// servidor Pulse real si no hay PipeWire, y se puede forzar con
/// `CLUTCHBOX_AUDIO_PULSE=1` o desactivar con `CLUTCHBOX_AUDIO_PIPEWIRE=1`.
fn audio_uses_pulse() -> bool {
    static PULSE: OnceLock<bool> = OnceLock::new();
    *PULSE.get_or_init(|| {
        if std::env::var_os("CLUTCHBOX_AUDIO_PIPEWIRE").is_some() {
            return false;
        }
        if std::env::var_os("CLUTCHBOX_AUDIO_PULSE").is_some() {
            return true;
        }
        Command::new("timeout")
            .args(["2", "pactl", "info"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .is_some_and(|output| String::from_utf8_lossy(&output.stdout).contains("PipeWire"))
    })
}
fn audio_src_for(device: &str, pulse: bool) -> String {
    if pulse {
        return match device {
            "@DEFAULT_MONITOR@" => pulse_default_monitor(),
            _ => pulse_src(device),
        };
    }
    match device {
        "@DEFAULT_SOURCE@" => format!("pipewiresrc name={}", audio_source_name()),
        "@DEFAULT_MONITOR@" => pipewire_default_monitor(),
        _ if device.ends_with(".monitor") => pipewire_monitor(device),
        _ => format!(
            "pipewiresrc name={} target-object=\"{device}\"",
            audio_source_name()
        ),
    }
}
fn audio_src(device: &str) -> String {
    audio_src_for(device, audio_uses_pulse())
}
const SIGNAL_THRESHOLD: f32 = 1.8e-4;
fn buffer_peak(format: &str, data: &[u8]) -> f32 {
    let mut peak: f32 = 0.0;
    match format {
        "F32LE" => {
            for chunk in data.chunks_exact(4) {
                let value = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                peak = peak.max(value.abs());
            }
        }
        "F64LE" => {
            for chunk in data.chunks_exact(8) {
                let value = f64::from_le_bytes([
                    chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
                ]);
                peak = peak.max(value.abs() as f32);
            }
        }
        "S32LE" => {
            for chunk in data.chunks_exact(4) {
                let value = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                peak = peak.max(value.unsigned_abs() as f32 / 2_147_483_648.0);
            }
        }
        "S16LE" => {
            for chunk in data.chunks_exact(2) {
                let value = i16::from_le_bytes([chunk[0], chunk[1]]);
                peak = peak.max(value.unsigned_abs() as f32 / 32_768.0);
            }
        }
        "S24LE" => {
            for chunk in data.chunks_exact(3) {
                let raw = i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8;
                peak = peak.max(raw.unsigned_abs() as f32 / 8_388_608.0);
            }
        }
        "U8" => {
            for &byte in data {
                let value = (f32::from(byte) - 128.0) / 128.0;
                peak = peak.max(value.abs());
            }
        }
        _ => {}
    }
    peak
}
fn mixer_input_pad(source: &gst::Element) -> Option<gst::Pad> {
    let mut pad = source.static_pad("src")?;
    for _ in 0..32 {
        let peer = pad.peer()?;
        let parent = peer.parent_element()?;
        if parent.name() == "amix" {
            return Some(peer);
        }
        pad = parent.static_pad("src")?;
    }
    None
}
pub const MIX_ACTIVITY_KEY: &str = "@mix";
fn attach_activity_probe(
    pad: &gst::Pad,
    device: &str,
    activity: &Arc<Mutex<HashMap<String, BranchActivity>>>,
    started: Instant,
) {
    let device = device.to_string();
    if let Ok(mut states) = activity.lock() {
        states.entry(device.clone()).or_insert(BranchActivity {
            peak: 0.0,
            last_signal_ms: started.elapsed().as_millis() as u64,
            buffers: 0,
            silent_buffers: 0,
        });
    }
    let activity = Arc::clone(activity);
    pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
        let Some(buffer) = info.buffer() else {
            return gst::PadProbeReturn::Ok;
        };
        let format = pad
            .current_caps()
            .and_then(|caps| caps.structure(0).map(|s| s.to_owned()))
            .and_then(|structure| structure.get::<String>("format").ok())
            .unwrap_or_default();
        let Ok(map) = buffer.map_readable() else {
            return gst::PadProbeReturn::Ok;
        };
        let peak = buffer_peak(&format, map.as_slice());
        let now_ms = started.elapsed().as_millis() as u64;
        if let Ok(mut states) = activity.lock() {
            let state = states.entry(device.clone()).or_default();
            state.peak = peak;
            state.buffers = state.buffers.saturating_add(1);
            if peak >= SIGNAL_THRESHOLD {
                state.last_signal_ms = now_ms;
            } else {
                state.silent_buffers = state.silent_buffers.saturating_add(1);
            }
        }
        gst::PadProbeReturn::Ok
    });
}
fn attach_activity_probes(
    pipeline: &gst::Pipeline,
    activity: &Arc<Mutex<HashMap<String, BranchActivity>>>,
    started: Instant,
) {
    let mut attached: Vec<String> = Vec::new();
    let mut mixer: Option<gst::Element> = None;
    for element in pipeline.iterate_elements() {
        let Ok(element) = element else {
            continue;
        };
        if element.name() == "amix" {
            mixer = Some(element.clone());
        }
        let property = match element.factory().map(|factory| factory.name()) {
            Some(name) if name == "pulsesrc" => "device",
            Some(name) if name == "pipewiresrc" => "target-object",
            _ => continue,
        };
        let Some(device) = element.property::<Option<String>>(property) else {
            continue;
        };
        if device.is_empty() {
            continue;
        }
        let Some(pad) = mixer_input_pad(&element).or_else(|| element.static_pad("src")) else {
            continue;
        };
        attach_activity_probe(&pad, &device, activity, started);
        attached.push(device);
    }
    let mut mix_probed = false;
    if let Some(pad) = mixer.and_then(|mixer| mixer.static_pad("src")) {
        attach_activity_probe(&pad, MIX_ACTIVITY_KEY, activity, started);
        mix_probed = true;
    }
    eprintln!(
        "clutchbox-capture: sondas de audio en {} rama(s): {attached:?}{}",
        attached.len(),
        if mix_probed {
            " + salida del mezclador"
        } else {
            ""
        }
    );
}
const PRESET_MIC_GAIN_DB: f64 = 20.0;
const MIC_DSP: &str = "audiocheblimit mode=high-pass cutoff=100";
fn volume_name(id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("vol_{hash:016x}")
}
fn volume_stages(device: &str, gain_db: f64) -> String {
    let half = db_to_linear(gain_db / 2.0);
    let base = volume_name(device);
    format!("volume name={base}_0 volume={half:.6} ! volume name={base}_1 volume={half:.6}")
}
fn mic_branch(device: &str, gain_db: f64) -> String {
    format!(
        "{} ! audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=1 \
         ! {MIC_DSP} ! {} \
         ! audioconvert ! audio/x-raw,rate=48000,channels=2",
        audio_src(device),
        volume_stages(device, gain_db)
    )
}
fn monitor_branch(device: &str, gain_db: f64) -> String {
    format!(
        "{} ! audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=2 \
         ! {}",
        audio_src(device),
        volume_stages(device, gain_db)
    )
}
fn name_thread(name: &str) {
    let mut buf = [0i8; 16];
    let bytes = name.as_bytes();
    let len = bytes.len().min(15);
    for (slot, byte) in buf.iter_mut().zip(bytes.iter().take(len)) {
        *slot = *byte as i8;
    }
    unsafe {
        libc::pthread_setname_np(libc::pthread_self(), buf.as_ptr());
    }
}
fn boost_audio_threads() {
    const RT_PRIORITY: libc::c_int = 5;
    let Ok(entries) = std::fs::read_dir("/proc/self/task") else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = std::fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        let name = name.trim();
        let audio = name.starts_with("asrc")
            || name.starts_with("pulsesrc")
            || name.starts_with("amix")
            || name.starts_with("audiomixer")
            || name.starts_with("audiosrc")
            || name.starts_with("clutchbox-audio");
        if !audio {
            continue;
        }
        let Ok(tid) = entry.file_name().to_string_lossy().parse::<libc::pid_t>() else {
            continue;
        };
        let param = libc::sched_param {
            sched_priority: RT_PRIORITY,
        };
        let ret = unsafe { libc::sched_setscheduler(tid, libc::SCHED_FIFO, &param) };
        if ret == 0 {
            eprintln!(
                "clutchbox-capture: hilo de audio \"{name}\" ({tid}) -> SCHED_FIFO {RT_PRIORITY}"
            );
        }
    }
}
fn input_branch(input: &AudioInputSetting) -> String {
    if input.id.ends_with(".monitor") {
        monitor_branch(&input.id, input.gain_db)
    } else {
        mic_branch(&input.id, input.gain_db)
    }
}
fn mixer_branch(branches: Vec<String>, tail: &str) -> String {
    if branches.len() == 1 {
        return format!("{} ! {tail}", branches[0]);
    }
    let mut branch = format!(
        "audiomixer name=amix latency={AUDIO_MIX_LATENCY} ignore-inactive-pads=true ! {tail}"
    );
    for input in branches {
        // Decouple each source from the mixer with a queue so a stalled mixer
        // never backpressures the capture and makes PipeWire drop audio. The
        // queue can hold a backlog, so the mixer latency below must be larger
        // than queue + node latency or `audiomixer` starts dropping the
        // lagging branch for good.
        branch.push_str(&format!(
            "\n{input} ! audiobuffersplit output-buffer-duration=1/100 \
             ! queue max-size-buffers=0 max-size-time=200000000 max-size-bytes=0 ! amix."
        ));
    }
    branch
}
fn mix_inputs(inputs: &[&AudioInputSetting], tail: &str) -> String {
    let mut branches = Vec::with_capacity(inputs.len());
    for input in inputs {
        eprintln!(
            "clutchbox-capture: audio entrada \"{}\" {:+.1} dB",
            input.id, input.gain_db
        );
        branches.push(input_branch(input));
    }
    mixer_branch(branches, tail)
}
fn mix_branch(desktop: &[String], mic: Option<&str>, tail: &str) -> String {
    let mut branches: Vec<String> = desktop
        .iter()
        .map(|device| monitor_branch(device, 0.0))
        .collect();
    if let Some(mic) = mic {
        branches.push(mic_branch(mic, PRESET_MIC_GAIN_DB));
    }
    mixer_branch(branches, tail)
}
fn all_source_names() -> Option<Vec<String>> {
    let output = Command::new("timeout")
        .args(["2", "pactl", "list", "short", "sources"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(
        text.lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .map(str::to_string)
            .collect(),
    )
}
fn desktop_sources() -> Vec<String> {
    let output = std::process::Command::new("timeout")
        .args(["2", "pactl", "list", "short", "sources"])
        .output()
        .or_else(|_| {
            std::process::Command::new("pactl")
                .args(["list", "short", "sources"])
                .output()
        });
    let Ok(output) = output else {
        return vec!["@DEFAULT_MONITOR@".into()];
    };
    if !output.status.success() {
        return vec!["@DEFAULT_MONITOR@".into()];
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut monitors = parse_monitor_sources(&text);
    if monitors.is_empty() {
        monitors.push("@DEFAULT_MONITOR@".into());
    }
    monitors.truncate(8);
    monitors
}
fn parse_monitor_sources(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .filter(|name| name.ends_with(".monitor"))
        .map(str::to_string)
        .collect()
}
fn effective_resolution(
    requested: Option<(u32, u32)>,
    source: Option<(u32, u32)>,
) -> Option<(u32, u32)> {
    let even = |value: u32| (value / 2) * 2;
    let (width, height) = requested?;
    let (width, height) = (even(width.max(2)), even(height.max(2)));
    match source {
        Some((source_width, source_height)) if source_width >= 2 && source_height >= 2 => {
            let (source_width, source_height) = (even(source_width), even(source_height));
            Some((width.min(source_width), height.min(source_height)))
        }
        _ => Some((width, height)),
    }
}
fn video_tail(
    settings: &CaptureSettings,
    encoder: &str,
    source_size: Option<(u32, u32)>,
) -> String {
    let fps = settings.fps.max(1);
    let mut tail = String::new();
    tail.push_str("videoconvert ! videorate ! ");
    match effective_resolution(settings.resolution, source_size) {
        Some((width, height)) if source_size != Some((width, height)) => {
            tail.push_str(&format!(
                "videoscale ! video/x-raw,width={width},height={height},format=NV12,framerate={fps}/1 ! "
            ))
        }
        Some((width, height)) => {
            tail.push_str(&format!(
                "video/x-raw,width={width},height={height},format=NV12,framerate={fps}/1 ! "
            ))
        }
        None => tail.push_str(&format!("video/x-raw,format=NV12,framerate={fps}/1 ! ")),
    }
    match encoder {
        "vaapi" => tail.push_str(&format!(
            "vah264enc bitrate={} key-int-max={} ! ",
            settings.bitrate_kbps, fps
        )),
        _ => tail.push_str(&format!(
            "x264enc tune=zerolatency speed-preset=veryfast bitrate={} key-int-max={} ! ",
            settings.bitrate_kbps, fps
        )),
    }
    tail.push_str(
        "h264parse config-interval=-1 ! \
         video/x-h264,stream-format=byte-stream,alignment=au ! \
         appsink name=vsink sync=false max-buffers=0 drop=false",
    );
    tail
}
fn vaapi_available() -> bool {
    if gst::ElementFactory::find("vah264enc").is_none() {
        return false;
    }
    std::fs::read_dir("/dev/dri")
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
        })
        .unwrap_or(false)
}
impl CaptureEngine {
    pub fn start(settings: &CaptureSettings) -> Result<Self> {
        gst::init().context("inicializando GStreamer")?;
        if settings.source == Source::Test {
            return Self::start_with(settings, "x264");
        }
        if vaapi_available() {
            match Self::start_with(settings, "vaapi") {
                Ok(engine) => return Ok(engine),
                Err(vaapi_error) => {
                    eprintln!("clutchbox-capture: VAAPI falló ({vaapi_error:#}), usando x264");
                }
            }
        }
        Self::start_with(settings, "x264")
    }
    fn start_with(settings: &CaptureSettings, encoder: &str) -> Result<Self> {
        let mut portal = None;
        let mut portal_fd = None;
        let mut restore_token = settings.restore_token.clone();
        let mut streams = Vec::new();
        let mut geometry = None;
        // Diagnóstico: vídeo de prueba (sin portal) pero audio real del monitor
        // y del micrófono, para validar la captura de audio sin abrir un juego.
        let test_video = std::env::var_os("CLUTCHBOX_TEST_VIDEO").is_some();
        let video_head = match settings.source {
            Source::Portal if test_video => format!(
                "videotestsrc is-live=true pattern=smpte ! \
                 video/x-raw,width=1280,height=720,framerate={}/1 ! ",
                settings.fps.max(1)
            ),
            Source::Portal => {
                let session = PortalSession::open(
                    settings.cursor,
                    settings.restore_token.as_deref(),
                    settings.monitor_name.as_deref(),
                    settings.monitor_position,
                    settings.monitor_size,
                )
                .context("abriendo la sesión del portal")?;
                if let Some(token) = session.stream().restore_token.clone() {
                    restore_token = Some(token);
                }
                streams = session.stream().streams.clone();
                geometry = session.geometry();
                let fd: std::os::fd::OwnedFd = session.pipewire_fd()?.into();
                let head = format!(
                    "pipewiresrc name=vsrc path={} fd={} do-timestamp=true ! ",
                    session.stream().node_id,
                    std::os::fd::AsRawFd::as_raw_fd(&fd)
                );
                portal = Some(session);
                portal_fd = Some(fd);
                head
            }
            Source::Test => {
                format!(
                    "videotestsrc is-live=true pattern=smpte ! \
                 video/x-raw,width=1280,height=720,framerate={}/1 ! ",
                    settings.fps.max(1)
                )
            }
        };
        let audio = match settings.source {
            Source::Test => {
                if settings.audio == "none" {
                    None
                } else {
                    Some(
                        "audiotestsrc is-live=true wave=sine ! audioconvert ! audioresample ! \
                         audio/x-raw,rate=48000,channels=2 ! avenc_aac bitrate=160000 ! \
                         aacparse ! appsink name=asink sync=false max-buffers=0 drop=false"
                            .to_string(),
                    )
                }
            }
            Source::Portal => audio_branch(settings),
        };
        let video = video_tail(
            settings,
            if settings.source == Source::Test {
                "x264"
            } else {
                encoder
            },
            match settings.source {
                Source::Test => Some((1280, 720)),
                Source::Portal if test_video => Some((1280, 720)),
                Source::Portal => geometry.as_ref().and_then(|geometry| geometry.size),
            },
        );
        let description = match audio {
            Some(audio) => format!("{video_head}{video}\n{audio}"),
            None => format!("{video_head}{video}"),
        };
        if std::env::var_os("CLUTCHBOX_DEBUG_PIPELINE").is_some() {
            eprintln!("clutchbox-capture: pipeline completo:\n{description}");
        }
        let element = gst::parse::launch(&description)
            .with_context(|| format!("construyendo el pipeline:\n{description}"))?;
        let pipeline = element
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow::anyhow!("el pipeline no es un gst::Pipeline"))?;
        let vsink = pipeline
            .by_name("vsink")
            .and_then(|element| element.downcast::<AppSink>().ok())
            .context("falta el appsink de vídeo")?;
        vsink.set_property("emit-signals", false);
        let asink = pipeline
            .by_name("asink")
            .and_then(|element| element.downcast::<AppSink>().ok());
        if std::env::var_os("CLUTCHBOX_DEBUG_PIPELINE").is_some() {
            for input in &settings.audio_inputs {
                let base = volume_name(&input.id);
                for stage in ["_0", "_1"] {
                    match pipeline.by_name(&format!("{base}{stage}")) {
                        Some(volume) => {
                            eprintln!(
                                "clutchbox-capture: volume {base}{stage} = {}",
                                volume.property::<f64>("volume")
                            )
                        }
                        None => {
                            eprintln!("clutchbox-capture: falta el volume {base}{stage}")
                        }
                    }
                }
            }
        }
        let ring = match Ring::new(
            settings.buffer_seconds,
            &settings.buffer_storage,
            &settings.buffer_dir,
            settings.bitrate_kbps,
        ) {
            Ok(ring) => ring,
            Err(error) => {
                eprintln!(
                    "clutchbox-capture: anillo en disco no disponible ({error:#}), usando RAM"
                );
                Ring::new(
                    settings.buffer_seconds,
                    "ram",
                    &settings.buffer_dir,
                    settings.bitrate_kbps,
                )
                .context("creando el anillo en RAM")?
            }
        };
        let ring = Arc::new(Mutex::new(ring));
        let recorder: RecorderSlot = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let activity = Arc::new(Mutex::new(HashMap::new()));
        let audio_lag_ns = Arc::new(AtomicI64::new(i64::MIN));
        let started = Instant::now();
        attach_activity_probes(&pipeline, &activity, started);
        let mut threads = Vec::new();
        threads.push(spawn_pump(
            vsink,
            Kind::Video,
            Arc::clone(&ring),
            Arc::clone(&recorder),
            Arc::clone(&stop),
            Arc::clone(&audio_lag_ns),
        ));
        if let Some(asink) = asink {
            threads.push(spawn_pump(
                asink,
                Kind::Audio,
                Arc::clone(&ring),
                Arc::clone(&recorder),
                Arc::clone(&stop),
                Arc::clone(&audio_lag_ns),
            ));
        }
        let bus = pipeline.bus().context("bus del pipeline")?;
        {
            let bus = bus.clone();
            let stop = Arc::clone(&stop);
            let failed = Arc::clone(&failed);
            threads.push(std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    if let Some(message) = bus.timed_pop_filtered(
                        gst::ClockTime::from_mseconds(500),
                        &[gst::MessageType::Error, gst::MessageType::Eos],
                    ) {
                        if !stop.load(Ordering::SeqCst) {
                            eprintln!("clutchbox-capture: el pipeline terminó: {message:?}");
                            failed.store(true, Ordering::SeqCst);
                        }
                        break;
                    }
                }
            }));
        }
        pipeline.set_state(gst::State::Playing)?;
        boost_audio_threads();
        {
            let stop = Arc::clone(&stop);
            threads.push(std::thread::spawn(move || {
                for _ in 0..4 {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    boost_audio_threads();
                }
            }));
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(message) = bus.iter_filtered(&[gst::MessageType::Error]).next() {
                let detail = match message.view() {
                    gst::MessageView::Error(error) => {
                        format!("{} ({})", error.error(), error.debug().unwrap_or_default())
                    }
                    _ => "error desconocido".into(),
                };
                pipeline.set_state(gst::State::Null)?;
                if let Some(session) = &portal {
                    session.close();
                }
                anyhow::bail!("el motor no arrancó: {detail}");
            }
            {
                let ring = ring.lock().unwrap();
                if ring.has_video() {
                    break;
                }
            }
            if std::time::Instant::now() > deadline {
                pipeline.set_state(gst::State::Null)?;
                if let Some(session) = &portal {
                    session.close();
                }
                anyhow::bail!("el motor no entregó fotogramas en 10 s");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Ok(Self {
            pipeline,
            ring,
            recorder,
            portal,
            portal_fd,
            stop,
            threads,
            encoder: encoder.into(),
            restore_token,
            failed,
            activity,
            started,
            streams,
            geometry,
        })
    }
    pub fn streams(&self) -> &[crate::portal::StreamGeometry] {
        &self.streams
    }
    pub fn geometry(&self) -> Option<crate::portal::StreamGeometry> {
        self.geometry.clone()
    }
    pub fn encoder(&self) -> &str {
        &self.encoder
    }
    pub fn is_alive(&self) -> bool {
        !self.failed.load(Ordering::SeqCst)
            && matches!(
                self.pipeline.current_state(),
                gst::State::Playing | gst::State::Paused
            )
    }
    pub fn buffered_seconds(&self) -> f64 {
        self.ring.lock().unwrap().buffered_seconds()
    }
    pub fn age_seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }
    pub fn restore_token(&self) -> Option<String> {
        self.restore_token.clone()
    }
    pub fn audio_activity(&self) -> Vec<AudioActivity> {
        let now_ms = self.started.elapsed().as_millis() as u64;
        let states = self
            .activity
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        states
            .iter()
            .map(|(device, state)| AudioActivity {
                device: device.clone(),
                peak: state.peak,
                silent_seconds: now_ms.saturating_sub(state.last_signal_ms) as f64 / 1000.0,
                buffers: state.buffers,
                silent_buffers: state.silent_buffers,
            })
            .collect()
    }
    pub fn is_recording(&self) -> bool {
        self.recorder.lock().unwrap().is_some()
    }
    pub fn set_audio_gain(&self, id: &str, gain_db: f64) -> bool {
        let base = volume_name(id);
        let linear = db_to_linear(gain_db / 2.0);
        let mut found = true;
        for stage in ["_0", "_1"] {
            match self.pipeline.by_name(&format!("{base}{stage}")) {
                Some(element) => element.set_property("volume", linear),
                None => found = false,
            }
        }
        if found {
            eprintln!(
                "clutchbox-capture: ganancia en caliente \"{id}\" {gain_db:+.1} dB -> volume={:.6} x2",
                linear
            );
        } else {
            eprintln!(
                "clutchbox-capture: sin volume para \"{id}\" (el motor no está en modo personalizado)"
            );
        }
        found
    }
    pub fn save_clip(&self, seconds: Option<u32>, path: &Path) -> Result<PathBuf> {
        let age = self.started.elapsed();
        if age < Duration::from_secs(3) {
            anyhow::bail!(
                "el motor aún se está asentando ({:.1} s); espera un momento y vuelve a intentarlo",
                age.as_secs_f64()
            );
        }
        let (snapshot, window) = {
            let ring = self.ring.lock().unwrap();
            (ring.snapshot(seconds), ring.window_seconds())
        };
        log_clip_diagnostics(&snapshot, window, age);
        write_snapshot(&snapshot, path)
    }
    pub fn start_recording(&self, path: &Path) -> Result<()> {
        let (video_caps, audio_caps) = {
            let ring = self.ring.lock().unwrap();
            (ring.video_caps.clone(), ring.audio_caps.clone())
        };
        let video_caps = video_caps.context("aún no hay vídeo codificado")?;
        let writer = ClipWriter::open(path, &video_caps, audio_caps.as_ref())?;
        *self.recorder.lock().unwrap() = Some(writer);
        Ok(())
    }
    pub fn stop_recording(&self) -> Result<Option<PathBuf>> {
        let writer = self.recorder.lock().unwrap().take();
        match writer {
            Some(writer) => Ok(Some(writer.finish()?)),
            None => Ok(None),
        }
    }
    pub fn stop(&mut self) {
        let _ = self.stop_recording();
        self.stop.store(true, Ordering::SeqCst);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
        let _ = self.pipeline.set_state(gst::State::Null);
        if let Some(session) = &self.portal {
            session.close();
        }
        let _ = &self.portal_fd;
    }
}
impl Drop for CaptureEngine {
    fn drop(&mut self) {
        self.stop();
    }
}
fn spawn_pump(
    sink: AppSink,
    kind: Kind,
    ring: Arc<Mutex<Ring>>,
    recorder: RecorderSlot,
    stop: Arc<AtomicBool>,
    audio_lag_ns: Arc<AtomicI64>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        name_thread(match kind {
            Kind::Video => "clutchbox-video",
            Kind::Audio => "clutchbox-audio",
        });
        let debug_av = std::env::var_os("CLUTCHBOX_DEBUG_AV").is_some();
        let mut video_clock = matches!(kind, Kind::Video).then(VideoClockCorrection::new);
        let mut seen = 0u64;
        let mut audio_peak_ns = i64::MIN;
        let mut audio_peak_at = 0i64;
        while !stop.load(Ordering::SeqCst) {
            let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_mseconds(200)) else {
                continue;
            };
            let Some(buffer) = sample.buffer() else {
                continue;
            };
            let caps = sample.caps().map(|caps| caps.to_owned());
            let to_running = |time: Option<gst::ClockTime>| {
                time.and_then(|time| {
                    sample
                        .segment()
                        .and_then(|segment| segment.downcast_ref::<gst::ClockTime>())
                        .and_then(|segment| segment.to_running_time(time))
                })
            };
            let mut pts = to_running(buffer.pts())
                .or_else(|| buffer.pts())
                .unwrap_or(gst::ClockTime::ZERO);
            let mut dts = to_running(buffer.dts()).or_else(|| buffer.dts());
            let mut correction_ns = 0i64;
            if let Some(correction) = video_clock.as_mut() {
                if let Some(now_ns) = pipeline_now_ns(&sink) {
                    let audio_lag = audio_lag_ns.load(Ordering::Relaxed);
                    if audio_lag != i64::MIN {
                        correction.set_target_ns(audio_lag);
                    }
                    correction_ns = correction.update(now_ns, pts.nseconds() as i64);
                    if correction_ns != 0 {
                        pts = shift_time(pts, correction_ns);
                        dts = dts.map(|dts| shift_time(dts, correction_ns));
                    }
                }
            } else if let Some(now_ns) = pipeline_now_ns(&sink) {
                let lag = pts.nseconds() as i64 - now_ns;
                if audio_peak_ns == i64::MIN || lag > audio_peak_ns {
                    audio_peak_ns = lag;
                } else {
                    let elapsed = (now_ns - audio_peak_at).max(0) as f64;
                    let decayed = audio_peak_ns as f64 - elapsed * 5e-4;
                    audio_peak_ns = decayed.max(lag as f64) as i64;
                }
                audio_peak_at = now_ns;
                if now_ns > 5_000_000_000 && (-1_000_000_000..=500_000_000).contains(&lag) {
                    audio_lag_ns.store(audio_peak_ns, Ordering::Relaxed);
                }
            }
            let packet = Packet::new(buffer.to_owned(), pts, dts);
            if debug_av {
                seen += 1;
                if seen % 120 == 1 {
                    let clock = sink.clock();
                    let now = clock
                        .as_ref()
                        .map(|clock| clock.time())
                        .zip(sink.base_time())
                        .map(|(now, base)| now.saturating_sub(base));
                    if let Some(now) = now {
                        let peak = if matches!(kind, Kind::Audio) {
                            format!(" peak={:+.3}", audio_peak_ns as f64 / 1e9)
                        } else {
                            String::new()
                        };
                        eprintln!(
                            "clutchbox-capture: av {:?} pts={:.3} now={:.3} lag={:+.3} corr={:+.3} clock={}{peak}",
                            kind, pts.seconds_f64(), now.seconds_f64(), pts.seconds_f64()
                            - now.seconds_f64(), correction_ns as f64 / 1e9, clock
                            .as_ref().map(| clock | clock.name()).unwrap_or_else(|| "?"
                            .into())
                        );
                    }
                }
            }
            if let Ok(mut guard) = recorder.lock() {
                if let Some(writer) = guard.as_mut() {
                    let ready = writer.needs_keyframe();
                    match kind {
                        Kind::Video => {
                            if !(ready && !packet.keyframe) {
                                let _ = writer.push_video(&packet);
                            }
                        }
                        Kind::Audio => {
                            if !ready {
                                let _ = writer.push_audio(&packet);
                            }
                        }
                    }
                }
            }
            let mut ring = ring.lock().unwrap();
            let result = match kind {
                Kind::Video => ring.push_video(packet, caps),
                Kind::Audio => ring.push_audio(packet, caps),
            };
            if let Err(error) = result {
                eprintln!("clutchbox-capture: no se pudo guardar en el anillo: {error:#}");
            }
        }
    })
}
#[derive(Default)]
struct GapStats {
    packets: usize,
    gaps: usize,
    max_gap_ms: f64,
    max_gap_at: f64,
}
fn gap_stats<I>(times: I, threshold: gst::ClockTime) -> GapStats
where
    I: IntoIterator<Item = gst::ClockTime>,
{
    let mut stats = GapStats::default();
    let mut origin = None;
    let mut previous = None;
    for pts in times {
        let first = *origin.get_or_insert(pts);
        if let Some(previous) = previous {
            let gap = pts.saturating_sub(previous);
            if gap > threshold {
                stats.gaps += 1;
                let ms = gap.mseconds() as f64;
                if ms > stats.max_gap_ms {
                    stats.max_gap_ms = ms;
                    stats.max_gap_at = previous.saturating_sub(first).seconds_f64();
                }
            }
        }
        stats.packets += 1;
        previous = Some(pts);
    }
    stats
}
fn caps_fps(caps: Option<&gst::Caps>) -> Option<f64> {
    let fraction = caps?.structure(0)?.get::<gst::Fraction>("framerate").ok()?;
    let denom = fraction.denom();
    if fraction.numer() == 0 || denom == 0 {
        None
    } else {
        Some(f64::from(fraction.numer()) / f64::from(denom))
    }
}
fn log_clip_diagnostics(snapshot: &Snapshot, window: f64, engine_age: std::time::Duration) {
    let fps = caps_fps(snapshot.video_caps.as_ref()).unwrap_or(60.0);
    let video_threshold =
        gst::ClockTime::from_nseconds((1.5 * 1_000_000_000.0 / fps.max(1.0)) as u64);
    let video = gap_stats(
        snapshot.video.iter().map(|packet| packet.pts()),
        video_threshold,
    );
    let audio = gap_stats(
        snapshot.audio.iter().map(|packet| packet.pts()),
        gst::ClockTime::from_mseconds(50),
    );
    let audio_total = snapshot.audio.len();
    let audio_silent = snapshot
        .audio
        .iter()
        .filter(|packet| packet.size() <= 10)
        .count();
    let mut silent_run = 0usize;
    let mut max_silent_run = 0usize;
    for packet in &snapshot.audio {
        if packet.size() <= 10 {
            silent_run += 1;
            max_silent_run = max_silent_run.max(silent_run);
        } else {
            silent_run = 0;
        }
    }
    let silent_pct = if audio_total == 0 {
        0.0
    } else {
        100.0 * audio_silent as f64 / audio_total as f64
    };
    let max_silent_s = max_silent_run as f64 * 1024.0 / 48000.0;
    eprintln!(
        "clutchbox-capture: clip diag ventana={window:.1}s motor={:.1}s \
         video={} paquetes {fps:.2}fps huecos={} max={:.0}ms@{:.2}s \
         audio={} paquetes huecos={} max={:.0}ms@{:.2}s \
         silencio={audio_silent}/{audio_total} ({silent_pct:.1}%) run={max_silent_s:.2}s",
        engine_age.as_secs_f64(),
        video.packets,
        video.gaps,
        video.max_gap_ms,
        video.max_gap_at,
        audio.packets,
        audio.gaps,
        audio.max_gap_ms,
        audio.max_gap_at,
    );
    if engine_age.as_secs_f64() + 1.0 < window {
        eprintln!(
            "clutchbox-capture: clip diag el motor arrancó hace {:.1}s y la ventana es de {window:.1}s: el clip puede empezar más tarde",
            engine_age.as_secs_f64()
        );
    }
}
fn write_snapshot(snapshot: &Snapshot, path: &Path) -> Result<PathBuf> {
    if snapshot.is_empty() {
        anyhow::bail!("el buffer está vacío (¿acabas de activarlo?)");
    }
    let video_caps = snapshot
        .video_caps
        .as_ref()
        .context("sin caps de vídeo en el buffer")?;
    let mut writer = ClipWriter::open(path, video_caps, snapshot.audio_caps.as_ref())?;
    let mut video = snapshot.video.iter().peekable();
    let mut audio = snapshot.audio.iter().peekable();
    loop {
        let take_video = match (video.peek(), audio.peek()) {
            (Some(v), Some(a)) => v.pts() <= a.pts(),
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };
        if take_video {
            if let Some(source) = video.next() {
                let packet = source.load()?;
                writer.push_video(&packet)?;
            }
        } else if let Some(source) = audio.next() {
            let packet = source.load()?;
            writer.push_audio(&packet)?;
        }
    }
    writer.finish()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gap_stats_counts_pts_jumps() {
        let times = [0, 16, 33, 200, 216].map(gst::ClockTime::from_mseconds);
        let stats = gap_stats(times, gst::ClockTime::from_mseconds(40));
        assert_eq!(stats.packets, 5);
        assert_eq!(stats.gaps, 1);
        assert!((stats.max_gap_ms - 167.0).abs() < 0.001);
        assert!((stats.max_gap_at - 0.033).abs() < 0.001);
    }
    #[test]
    fn parses_monitor_sources() {
        let text = "\
55\talsa_output.usb-DAC.analog-stereo.monitor\tPipeWire\ts16le 2ch 48000Hz\tSUSPENDED
56\talsa_input.usb-DAC.mono-fallback\tPipeWire\ts16le 1ch 48000Hz\tSUSPENDED
3432\talsa_output.pci-0000_03_00.1.hdmi-stereo-extra2.monitor\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED
";
        let monitors = parse_monitor_sources(text);
        assert_eq!(monitors.len(), 2);
        assert!(monitors[0].ends_with(".monitor"));
        assert!(monitors[1].contains("hdmi"));
    }
    fn audio_source_count(branch: &str) -> usize {
        branch.matches("pulsesrc").count() + branch.matches("pipewiresrc").count()
    }
    #[test]
    fn mix_includes_every_monitor_and_mic() {
        let branch = mix_branch(
            &["a.monitor".into(), "b.monitor".into()],
            Some("@DEFAULT_SOURCE@"),
            "appsink",
        );
        assert_eq!(audio_source_count(&branch), 3, "{branch}");
        assert_eq!(branch.matches("amix.").count(), 3);
        assert!(branch.contains("audiocheblimit"));
        assert!(!branch.contains("audiodynamic"));
    }
    #[test]
    fn gain_is_applied_per_input() {
        let inputs = [
            AudioInputSetting {
                id: "mic".into(),
                gain_db: -20.0,
            },
            AudioInputSetting {
                id: "game.monitor".into(),
                gain_db: 0.0,
            },
        ];
        let refs: Vec<&AudioInputSetting> = inputs.iter().collect();
        let branch = mix_inputs(&refs, "appsink");
        assert_eq!(audio_source_count(&branch), 2, "{branch}");
        assert_eq!(branch.matches("volume=0.316228").count(), 2);
        assert_eq!(branch.matches("volume=1.000000").count(), 2);
        assert!(branch.contains("\"mic\""), "{branch}");
        assert_eq!(branch.matches("audiocheblimit").count(), 1);
        assert_eq!(branch.matches("audiodynamic").count(), 0);
    }
    #[test]
    fn high_gain_is_split_between_two_valid_volumes() {
        let branch = monitor_branch("game.monitor", 30.0);
        assert_eq!(branch.matches("volume name=").count(), 2);
        let value = "volume=5.623413";
        assert_eq!(branch.matches(value).count(), 2, "{branch}");
    }
    #[test]
    fn buffer_peak_reads_common_formats() {
        assert!((buffer_peak("S16LE", &[0x00, 0x40]) - 0.5).abs() < 1e-4);
        assert!((buffer_peak("F32LE", &0.25f32.to_le_bytes()) - 0.25).abs() < 1e-6);
        let s32 = (-1_073_741_824i32).to_le_bytes();
        assert!((buffer_peak("S32LE", &s32) - 0.5).abs() < 1e-6);
        assert_eq!(buffer_peak("S16LE", &[0, 0, 0, 0]), 0.0);
        assert_eq!(buffer_peak("desconocido", &[255, 255, 255, 255]), 0.0);
        assert_eq!(buffer_peak("F32LE", &[0, 0, 0, 0]), 0.0);
    }
    #[test]
    fn volume_names_are_stable_and_unique() {
        assert_eq!(volume_name("mic"), volume_name("mic"));
        assert_ne!(volume_name("mic"), volume_name("game.monitor"));
        assert!(volume_name("mic").starts_with("vol_"));
    }
    #[test]
    fn mixer_input_pad_finds_the_branch_feed() {
        gst::init().unwrap();
        let description = "audiotestsrc is-live=false ! audiomixer name=amix ! fakesink";
        let pipeline = gst::parse::launch(description)
            .unwrap()
            .downcast::<gst::Pipeline>()
            .unwrap();
        let source = pipeline
            .iterate_elements()
            .into_iter()
            .flatten()
            .find(|element| element.factory().map(|f| f.name()) == Some("audiotestsrc".into()))
            .unwrap();
        let pad = mixer_input_pad(&source).expect("no encontró el pad del mezclador");
        assert_eq!(pad.parent_element().unwrap().name(), "amix");
        assert!(pad.name().starts_with("sink_"));
    }
    #[test]
    fn audio_mix_gives_slack_to_late_sources() {
        let single = mix_branch(&["a.monitor".into()], None, "appsink");
        assert!(!single.contains("audiomixer"));
        assert!(
            single.contains("pulsesrc") || single.contains("pipewiresrc"),
            "{single}"
        );

        let mixed = mix_branch(&["a.monitor".into(), "b.monitor".into()], None, "appsink");
        assert!(mixed.contains("audiomixer name=amix latency=1000000000 ignore-inactive-pads=true"));
        assert!(mixed.contains("! queue max-size-buffers=0 max-size-time=200000000"));
        assert_eq!(mixed.matches("! amix.").count(), 2, "{mixed}");
    }
    #[test]
    fn pipewire_sources_request_large_blocks() {
        let monitor = audio_src_for("a.monitor", false);
        assert!(monitor.contains("pipewiresrc name=asrc"), "{monitor}");
        assert!(monitor.contains("target-object=\"a\""), "{monitor}");
        assert!(monitor.contains("stream.capture.sink=true"), "{monitor}");
        assert!(
            monitor.contains("node.latency=(string)4800/48000"),
            "{monitor}"
        );
        let default = audio_src_for("@DEFAULT_SOURCE@", false);
        assert!(default.starts_with("pipewiresrc name=asrc"), "{default}");
    }
    #[test]
    fn pulse_sources_buffer_on_the_server() {
        let monitor = audio_src_for("a.monitor", true);
        assert!(monitor.contains("pulsesrc name=asrc"), "{monitor}");
        assert!(monitor.contains("device=\"a.monitor\""), "{monitor}");
        assert!(monitor.contains("buffer-time=400000"), "{monitor}");
        assert!(monitor.contains("latency-time=20000"), "{monitor}");
        let default = audio_src_for("@DEFAULT_SOURCE@", true);
        assert!(!default.contains("device="), "{default}");
    }
    #[test]
    fn pulse_src_omits_default_targets() {
        let default = pulse_src("@DEFAULT_SOURCE@");
        assert!(!default.contains("device="), "{default}");
        assert!(default.contains("do-timestamp=true"), "{default}");
        let named = pulse_src("game.monitor");
        assert!(named.contains("device=\"game.monitor\""), "{named}");
        assert!(named.contains("buffer-time=400000"), "{named}");
        assert!(named.contains("latency-time=20000"), "{named}");
    }
    #[test]
    fn single_input_skips_the_mixer() {
        let input = AudioInputSetting {
            id: "a.monitor".into(),
            gain_db: -6.0,
        };
        let branch = mix_inputs(&[&input], "appsink");
        assert!(!branch.contains("audiomixer"), "{branch}");
        assert!(
            branch.contains("pulsesrc") || branch.contains("pipewiresrc"),
            "{branch}"
        );
        assert!(branch.contains("! appsink"), "{branch}");

        let mic = AudioInputSetting {
            id: "mic".into(),
            gain_db: 0.0,
        };
        let mixed = mix_inputs(&[&input, &mic], "appsink");
        assert!(mixed.contains("audiomixer name=amix"), "{mixed}");
        assert_eq!(mixed.matches("! amix.").count(), 2, "{mixed}");
    }
    #[test]
    fn resolution_never_scales_above_the_source() {
        assert_eq!(
            effective_resolution(Some((3840, 2160)), Some((1920, 1080))),
            Some((1920, 1080))
        );
        assert_eq!(
            effective_resolution(Some((1280, 720)), Some((1920, 1080))),
            Some((1280, 720))
        );
        assert_eq!(effective_resolution(None, Some((1920, 1080))), None);
        assert_eq!(
            effective_resolution(Some((1921, 1081)), Some((1920, 1080))),
            Some((1920, 1080))
        );
        assert_eq!(
            effective_resolution(Some((1921, 1081)), None),
            Some((1920, 1080))
        );
    }
    #[test]
    fn video_tail_skips_videoscale_at_native_size() {
        let settings = CaptureSettings {
            resolution: Some((1920, 1080)),
            ..Default::default()
        };
        let native = video_tail(&settings, "vaapi", Some((1920, 1080)));
        assert!(!native.contains("videoscale"), "{native}");
        let scaled = video_tail(&settings, "vaapi", Some((2560, 1440)));
        assert!(scaled.contains("videoscale"), "{scaled}");
    }
    #[test]
    fn video_clock_correction_cancels_slow_drift() {
        let mut correction = VideoClockCorrection::new();
        let frame = 1_000_000_000.0 / 60.0;
        let mut pts = 0.0f64;
        let mut now = 0.0f64;
        let mut corr = 0i64;
        for _ in 0..60 * 60 * 5 {
            now += frame;
            pts += frame * (1.0 - 530e-6);
            corr = correction.update(now as i64, pts as i64);
        }
        assert!(now - pts > 100_000_000.0, "la prueba no genera deriva");
        let lag = pts + corr as f64 - now;
        assert!(
            (lag - VideoClockCorrection::TARGET_LAG_NS).abs() < 30_000_000.0,
            "la corrección no ancla el PTS: lag={lag} ns"
        );
    }
    #[test]
    fn video_clock_correction_freezes_during_portal_catch_up() {
        let mut correction = VideoClockCorrection::new();
        let frame = 16_666_667i64;
        let mut now = 0i64;
        let mut pts = 0i64;
        for _ in 0..120 {
            now += frame;
            pts += frame;
            correction.update(now, pts);
        }
        let before = correction.corr_ns;
        now += 10_000_000_000;
        correction.update(now, pts);
        for _ in 0..636 {
            now += 2_358_490;
            pts += frame;
            correction.update(now, pts);
        }
        assert!(
            (correction.corr_ns - before).abs() < 5_000_000.0,
            "la recuperación contaminó la corrección: {before} -> {}",
            correction.corr_ns
        );
        for _ in 0..60 * 8 {
            now += frame;
            pts += frame;
            correction.update(now, pts);
        }
        let lag = pts + correction.corr_ns.round() as i64 - now;
        assert!(
            (lag as f64 - VideoClockCorrection::TARGET_LAG_NS).abs() < 50_000_000.0,
            "el PLL no recuperó el desfase tras el tirón: lag={lag}"
        );
    }
    #[test]
    fn video_clock_correction_recovers_a_permanent_offset() {
        let mut correction = VideoClockCorrection::new();
        let frame = 16_666_667i64;
        let mut now = 0i64;
        let mut pts = 0i64;
        let mut corr = 0i64;
        for _ in 0..120 {
            now += frame;
            pts += frame;
            corr = correction.update(now, pts);
        }
        now += 5_000_000_000;
        correction.update(now, pts);
        for _ in 0..60 * 6 {
            now += frame;
            pts += frame;
            corr = correction.update(now, pts);
        }
        let lag = pts + corr - now;
        assert!(
            (lag as f64 - VideoClockCorrection::TARGET_LAG_NS).abs() < 50_000_000.0,
            "el PLL no corrigió el desfase permanente: lag={lag}"
        );
    }
    #[test]
    fn video_clock_correction_follows_the_audio_target() {
        let mut correction = VideoClockCorrection::new();
        let frame = 16_666_667i64;
        let mut now = 0i64;
        let mut pts = 0i64;
        let mut corr = 0i64;
        for _ in 0..120 {
            now += frame;
            pts += frame;
            corr = correction.update(now, pts);
        }
        for _ in 0..60 * 20 {
            now += frame;
            pts += frame;
            correction.set_target_ns(-300_000_000);
            corr = correction.update(now, pts);
        }
        let lag = pts + corr - now;
        assert!(
            (lag as f64 + 300_000_000.0).abs() < 30_000_000.0,
            "el PLL no siguió al audio: lag={lag}"
        );
        for _ in 0..60 * 10 {
            now += frame;
            pts += frame;
            correction.set_target_ns(-5_000_000_000);
            corr = correction.update(now, pts);
        }
        let lag = pts + corr - now;
        assert!(
            lag as f64 > -700_000_000.0,
            "el objetivo no se limitó: lag={lag}"
        );
    }
    #[test]
    fn pipewiresrc_reads_target_object_before_playing() {
        gst::init().unwrap();
        let element = gst::ElementFactory::make("pipewiresrc").build().unwrap();
        element.set_property("target-object", "alsa_output.foo.monitor");
        let read = element.property::<Option<String>>("target-object");
        assert_eq!(read.as_deref(), Some("alsa_output.foo.monitor"));
    }
    #[test]
    fn db_to_linear_clamps() {
        assert!((db_to_linear(0.0) - 1.0).abs() < 1e-9);
        assert!((db_to_linear(-20.0) - 0.1).abs() < 1e-9);
        assert!(db_to_linear(-200.0) > 0.0);
    }
}
