//! LDPlayer-standard automation subsystem:
//! 1. Visual Keymap Manager (single tap, WASD 8-direction stick, rapid-fire auto-tap, macro script)
//! 2. Operation Recorder & Loop Replayer (normalized coordinates, speed multiplier, loop count/interval)
//! 3. Multi-Instance Synchronizer (fans out pointer/wheel/key actions from master to selected slaves)

use crate::driver::{PlatformKind, PointerBatch, TouchPointer, WheelInput};
use mipo_sidecar_rpc::{RpcErr, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeymapItem {
    pub id: String,
    /// "tap" | "wasd" | "rapid" | "macro"
    pub kind: String,
    pub label: String,
    /// Primary bound key (e.g. "Q", "Space", "WASD")
    pub key: String,
    pub nx: f64,
    pub ny: f64,
    /// Radius for WASD wheel in normalized coordinates (0.06..0.22)
    #[serde(default = "default_radius")]
    pub radius: f64,
    /// Taps per second for "rapid" mode
    #[serde(default = "default_rate")]
    pub rate_hz: u32,
    /// Optional macro steps: [{ "nx": 0.5, "ny": 0.5, "delayMs": 120 }]
    #[serde(default)]
    pub steps: Vec<Value>,
}

fn default_radius() -> f64 {
    0.11
}
fn default_rate() -> u32 {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeymapProfile {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub device_id: String,
    pub items: Vec<KeymapItem>,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedAction {
    pub offset_ms: u64,
    /// "pointer" | "wheel" | "key" | "text"
    pub kind: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedScript {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub created_at_ms: i64,
    pub duration_ms: u64,
    pub actions: Vec<RecordedAction>,
}

#[derive(Debug, Clone, Default)]
struct ActiveRecording {
    name: String,
    platform: String,
    started_at_ms: i64,
    actions: Vec<RecordedAction>,
}

pub type InputDispatchFn = Arc<dyn Fn(PlatformKind, &str, &str, Value) + Send + Sync>;

pub struct AutomationEngine {
    data_dir: PathBuf,
    keymaps: Mutex<HashMap<String, KeymapProfile>>,
    scripts: Mutex<HashMap<String, RecordedScript>>,
    recording: Mutex<Option<ActiveRecording>>,
    replay_stop: Mutex<Option<Arc<AtomicBool>>>,
    replaying_script_id: Mutex<String>,
    sync_enabled: Mutex<bool>,
    sync_master: Mutex<Option<(PlatformKind, String)>>,
    sync_targets: Mutex<HashSet<(PlatformKind, String)>>,
}

impl AutomationEngine {
    pub fn new(data_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&data_dir);
        let engine = Self {
            data_dir,
            keymaps: Mutex::new(HashMap::new()),
            scripts: Mutex::new(HashMap::new()),
            recording: Mutex::new(None),
            replay_stop: Mutex::new(None),
            replaying_script_id: Mutex::new(String::new()),
            sync_enabled: Mutex::new(false),
            sync_master: Mutex::new(None),
            sync_targets: Mutex::new(HashSet::new()),
        };
        engine.load_from_disk();
        engine
    }

    fn keymaps_path(&self) -> PathBuf {
        self.data_dir.join("keymaps.json")
    }

    fn scripts_path(&self) -> PathBuf {
        self.data_dir.join("recorded_scripts.json")
    }

    fn load_from_disk(&self) {
        if let Ok(raw) = fs::read_to_string(self.keymaps_path())
            && let Ok(list) = serde_json::from_str::<Vec<KeymapProfile>>(&raw)
            && let Ok(mut guard) = self.keymaps.lock()
        {
            for p in list {
                guard.insert(p.id.clone(), p);
            }
        }
        if let Ok(raw) = fs::read_to_string(self.scripts_path())
            && let Ok(list) = serde_json::from_str::<Vec<RecordedScript>>(&raw)
            && let Ok(mut guard) = self.scripts.lock()
        {
            for s in list {
                guard.insert(s.id.clone(), s);
            }
        }
    }

    fn persist_keymaps(&self) {
        if let Ok(guard) = self.keymaps.lock() {
            let list: Vec<&KeymapProfile> = guard.values().collect();
            if let Ok(json_str) = serde_json::to_string_pretty(&list) {
                let _ = fs::write(self.keymaps_path(), json_str);
            }
        }
    }

    fn persist_scripts(&self) {
        if let Ok(guard) = self.scripts.lock() {
            let list: Vec<&RecordedScript> = guard.values().collect();
            if let Ok(json_str) = serde_json::to_string_pretty(&list) {
                let _ = fs::write(self.scripts_path(), json_str);
            }
        }
    }

    // ---- Keymap Management ----

    pub fn get_keymap(&self, platform: PlatformKind, device_id: &str) -> KeymapProfile {
        let key = format!("{}:{}", platform.as_str(), device_id.trim());
        if let Ok(guard) = self.keymaps.lock()
            && let Some(existing) = guard.get(&key)
        {
            return existing.clone();
        }
        Self::default_keymap(platform, device_id)
    }

    pub fn default_keymap(platform: PlatformKind, device_id: &str) -> KeymapProfile {
        let key = format!("{}:{}", platform.as_str(), device_id.trim());
        KeymapProfile {
            id: key,
            name: "雷电标准方案".to_owned(),
            platform: platform.as_str().to_owned(),
            device_id: device_id.trim().to_owned(),
            items: vec![
                KeymapItem {
                    id: "km-wasd".to_owned(),
                    kind: "wasd".to_owned(),
                    label: "WASD".to_owned(),
                    key: "WASD".to_owned(),
                    nx: 0.22,
                    ny: 0.76,
                    radius: 0.11,
                    rate_hz: 0,
                    steps: Vec::new(),
                },
                KeymapItem {
                    id: "km-space".to_owned(),
                    kind: "tap".to_owned(),
                    label: "Space".to_owned(),
                    key: "Space".to_owned(),
                    nx: 0.84,
                    ny: 0.80,
                    radius: 0.05,
                    rate_hz: 0,
                    steps: Vec::new(),
                },
                KeymapItem {
                    id: "km-j".to_owned(),
                    kind: "tap".to_owned(),
                    label: "J".to_owned(),
                    key: "J".to_owned(),
                    nx: 0.76,
                    ny: 0.72,
                    radius: 0.05,
                    rate_hz: 0,
                    steps: Vec::new(),
                },
                KeymapItem {
                    id: "km-k".to_owned(),
                    kind: "rapid".to_owned(),
                    label: "K 连击".to_owned(),
                    key: "K".to_owned(),
                    nx: 0.86,
                    ny: 0.64,
                    radius: 0.05,
                    rate_hz: 8,
                    steps: Vec::new(),
                },
            ],
            updated_at_ms: now_ms(),
        }
    }

    pub fn save_keymap(&self, mut profile: KeymapProfile) -> KeymapProfile {
        let key = format!(
            "{}:{}",
            PlatformKind::parse(&profile.platform).as_str(),
            profile.device_id.trim()
        );
        profile.id = key.clone();
        profile.updated_at_ms = now_ms();
        if let Ok(mut guard) = self.keymaps.lock() {
            guard.insert(key, profile.clone());
        }
        self.persist_keymaps();
        profile
    }

    /// Compute normalized touch destination `(nx, ny)` for an 8-direction WASD stick.
    #[allow(dead_code)]
    pub fn wasd_vector(center_x: f64, center_y: f64, radius: f64, up: bool, down: bool, left: bool, right: bool) -> (f64, f64, bool) {
        let dx: f64 = (if right { 1.0 } else { 0.0 }) - (if left { 1.0 } else { 0.0 });
        let dy: f64 = (if down { 1.0 } else { 0.0 }) - (if up { 1.0 } else { 0.0 });
        if dx == 0.0 && dy == 0.0 {
            return (center_x.clamp(0.02, 0.98), center_y.clamp(0.02, 0.98), false);
        }
        let mag = dx.hypot(dy).max(1e-6);
        let r = radius.clamp(0.04, 0.25);
        let tx = (center_x + (dx / mag) * r).clamp(0.02, 0.98);
        let ty = (center_y + (dy / mag) * r).clamp(0.02, 0.98);
        (tx, ty, true)
    }

    // ---- Operation Recorder & Loop Replayer ----

    pub fn start_recording(&self, platform: PlatformKind, name: &str) -> Value {
        let clean = if name.trim().is_empty() {
            format!("录制脚本-{}", now_ms() % 100_000)
        } else {
            name.trim().to_owned()
        };
        if let Ok(mut g) = self.recording.lock() {
            *g = Some(ActiveRecording {
                name: clean.clone(),
                platform: platform.as_str().to_owned(),
                started_at_ms: now_ms(),
                actions: Vec::new(),
            });
        }
        json!({ "ok": true, "recording": true, "name": clean })
    }

    pub fn record_event(&self, kind: &str, payload: Value) {
        if let Ok(mut g) = self.recording.lock()
            && let Some(ref mut rec) = *g
        {
            if rec.actions.len() >= 2000 {
                return;
            }
            let offset = (now_ms() - rec.started_at_ms).max(0) as u64;
            rec.actions.push(RecordedAction {
                offset_ms: offset,
                kind: kind.to_owned(),
                payload,
            });
        }
    }

    pub fn stop_recording(&self) -> Result<RecordedScript, RpcErr> {
        let rec = self
            .recording
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .ok_or_else(|| RpcErr::new("NOT_RECORDING", "当前未在录制操作脚本"))?;
        let duration_ms = rec.actions.last().map(|a| a.offset_ms).unwrap_or(0);
        let script = RecordedScript {
            id: format!("rec_{}", &Uuid::new_v4().simple().to_string()[..10]),
            name: rec.name,
            platform: rec.platform,
            created_at_ms: now_ms(),
            duration_ms,
            actions: rec.actions,
        };
        if let Ok(mut guard) = self.scripts.lock() {
            guard.insert(script.id.clone(), script.clone());
        }
        self.persist_scripts();
        Ok(script)
    }

    pub fn list_scripts(&self) -> Vec<RecordedScript> {
        let mut out: Vec<RecordedScript> = self
            .scripts
            .lock()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default();
        out.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
        out
    }

    pub fn delete_script(&self, id: &str) -> bool {
        let removed = self
            .scripts
            .lock()
            .map(|mut g| g.remove(id.trim()).is_some())
            .unwrap_or(false);
        if removed {
            self.persist_scripts();
        }
        removed
    }

    pub fn is_recording(&self) -> bool {
        self.recording.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn active_replay_id(&self) -> String {
        self.replaying_script_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn stop_replay(&self) {
        if let Ok(mut g) = self.replay_stop.lock()
            && let Some(flag) = g.take()
        {
            flag.store(true, Ordering::Relaxed);
        }
        if let Ok(mut id) = self.replaying_script_id.lock() {
            id.clear();
        }
    }

    pub fn play_script(
        self: &Arc<Self>,
        script_id: &str,
        platform: PlatformKind,
        device_id: &str,
        loops: u32,
        speed: f64,
        interval_ms: u64,
        dispatch: InputDispatchFn,
    ) -> Result<Value, RpcErr> {
        self.stop_replay();
        let script = self
            .scripts
            .lock()
            .ok()
            .and_then(|g| g.get(script_id.trim()).cloned())
            .ok_or_else(|| RpcErr::new("SCRIPT_NOT_FOUND", "找不到指定的操作录制脚本"))?;

        let stop = Arc::new(AtomicBool::new(false));
        if let Ok(mut g) = self.replay_stop.lock() {
            *g = Some(Arc::clone(&stop));
        }
        if let Ok(mut id) = self.replaying_script_id.lock() {
            *id = script.id.clone();
        }

        let eff_loops = loops.clamp(1, 999);
        let eff_speed = speed.clamp(0.25, 4.0);
        let eff_interval = interval_ms.min(60_000);
        let dev_id = device_id.trim().to_owned();
        let this = Arc::clone(self);

        let _ = thread::Builder::new()
            .name("mipo-emu-replay".to_owned())
            .spawn(move || {
                for lp in 0..eff_loops {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut prev_offset = 0u64;
                    for act in &script.actions {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let delta = act.offset_ms.saturating_sub(prev_offset);
                        prev_offset = act.offset_ms;
                        let wait_ms = ((delta as f64) / eff_speed).round() as u64;
                        if wait_ms > 0 {
                            let mut slept = 0u64;
                            while slept < wait_ms && !stop.load(Ordering::Relaxed) {
                                let step = (wait_ms - slept).min(25);
                                thread::sleep(Duration::from_millis(step));
                                slept += step;
                            }
                        }
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        (dispatch)(platform, &dev_id, &act.kind, act.payload.clone());
                    }
                    if lp + 1 < eff_loops && eff_interval > 0 && !stop.load(Ordering::Relaxed) {
                        let mut slept = 0u64;
                        while slept < eff_interval && !stop.load(Ordering::Relaxed) {
                            let step = (eff_interval - slept).min(50);
                            thread::sleep(Duration::from_millis(step));
                            slept += step;
                        }
                    }
                }
                if let Ok(mut id) = this.replaying_script_id.lock()
                    && *id == script.id
                {
                    id.clear();
                }
            });

        Ok(json!({
            "ok": true,
            "playing": true,
            "scriptId": script_id,
            "loops": eff_loops,
            "speed": eff_speed,
        }))
    }

    // ---- Multi-Instance Synchronizer ----

    pub fn set_sync_state(
        &self,
        enabled: bool,
        master: Option<(PlatformKind, String)>,
        targets: Vec<(PlatformKind, String)>,
    ) -> Value {
        if let Ok(mut e) = self.sync_enabled.lock() {
            *e = enabled;
        }
        if let Ok(mut m) = self.sync_master.lock() {
            *m = master.clone();
        }
        if let Ok(mut t) = self.sync_targets.lock() {
            t.clear();
            for pair in targets {
                if Some(&pair) != master.as_ref() {
                    t.insert(pair);
                }
            }
        }
        self.sync_status()
    }

    pub fn sync_status(&self) -> Value {
        let enabled = self.sync_enabled.lock().map(|g| *g).unwrap_or(false);
        let master = self.sync_master.lock().ok().and_then(|g| g.clone());
        let targets: Vec<Value> = self
            .sync_targets
            .lock()
            .map(|g| {
                g.iter()
                    .map(|(p, id)| json!({ "platform": p.as_str(), "deviceId": id }))
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "enabled": enabled,
            "master": master.map(|(p, id)| json!({ "platform": p.as_str(), "deviceId": id })),
            "targets": targets,
        })
    }

    pub fn slave_targets_for(&self, platform: PlatformKind, device_id: &str) -> Vec<(PlatformKind, String)> {
        if !self.sync_enabled.lock().map(|g| *g).unwrap_or(false) {
            return Vec::new();
        }
        let is_master = self
            .sync_master
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .map(|(p, id)| p == platform && id == device_id)
            .unwrap_or(true);
        if !is_master {
            return Vec::new();
        }
        self.sync_targets
            .lock()
            .map(|g| {
                g.iter()
                    .filter(|(p, id)| !(*p == platform && id == device_id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn record_pointer_batch(&self, batch: &PointerBatch) {
        if let Ok(v) = serde_json::to_value(batch) {
            self.record_event("pointer", v);
        }
    }

    pub fn record_wheel_input(&self, wheel: &WheelInput) {
        if let Ok(v) = serde_json::to_value(wheel) {
            self.record_event("wheel", v);
        }
    }

    pub fn record_key(&self, key: &str) {
        self.record_event("key", json!({ "key": key }));
    }

    pub fn record_text(&self, text: &str) {
        self.record_event("text", json!({ "text": text }));
    }

    pub fn make_tap_batch(nx: f64, ny: f64) -> PointerBatch {
        PointerBatch {
            action: "tap".to_owned(),
            pointers: vec![TouchPointer {
                id: 0,
                nx,
                ny,
                pressure: 1,
            }],
            end_nx: None,
            end_ny: None,
            duration_ms: Some(45),
        }
    }
}
