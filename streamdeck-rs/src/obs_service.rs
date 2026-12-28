use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use crossbeam_channel::{Receiver, Sender};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Message, WebSocket};

use crate::config::ObsSettings;
use crate::logger;

#[derive(Debug, Clone)]
pub struct ObsStatus {
    pub connected: bool,
    pub detail: String,
    pub version: String,
    pub scenes: Vec<String>,
    pub inputs: Vec<String>,
}

impl Default for ObsStatus {
    fn default() -> Self {
        Self {
            connected: false,
            detail: "Desconectado de OBS".into(),
            version: String::new(),
            scenes: Vec::new(),
            inputs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ObsRequest {
    pub action: String,
    pub input: String,
    pub scene: String,
    pub source: String,
    pub reply: Sender<Result<String, String>>,
}

#[derive(Clone)]
pub struct ObsHandle {
    pub status: Arc<Mutex<ObsStatus>>,
    req_tx: Sender<ObsCmd>,
}

enum ObsCmd {
    Action(ObsRequest),
    Reconnect(ObsSettings),
    RefreshMeta,
    Stop,
}

impl ObsHandle {
    pub fn start(initial: ObsSettings, on_update: Sender<()>) -> Self {
        let status = Arc::new(Mutex::new(ObsStatus::default()));
        let status_clone = Arc::clone(&status);
        let (req_tx, req_rx) = crossbeam_channel::unbounded::<ObsCmd>();

        thread::Builder::new()
            .name("obs-ws".into())
            .spawn(move || {
                run_obs_loop(initial, status_clone, req_rx, on_update);
            })
            .expect("No se pudo iniciar hilo OBS");

        Self { status, req_tx }
    }

    pub fn get_status(&self) -> ObsStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn reconnect(&self, cfg: ObsSettings) {
        let _ = self.req_tx.send(ObsCmd::Reconnect(cfg));
    }

    pub fn refresh_meta(&self) {
        let _ = self.req_tx.send(ObsCmd::RefreshMeta);
    }

    pub fn execute_sync(
        &self,
        action: String,
        input: String,
        scene: String,
        source: String,
    ) -> Result<String, String> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.req_tx
            .send(ObsCmd::Action(ObsRequest {
                action,
                input,
                scene,
                source,
                reply: tx,
            }))
            .map_err(|_| "Motor OBS detenido.".to_string())?;
        rx.recv_timeout(Duration::from_secs(6))
            .map_err(|_| "Tiempo de espera agotado esperando respuesta de OBS.".to_string())?
    }

    pub fn stop(&self) {
        let _ = self.req_tx.send(ObsCmd::Stop);
    }
}

type WsClient = WebSocket<MaybeTlsStream<TcpStream>>;

fn set_status(status: &Arc<Mutex<ObsStatus>>, on_update: &Sender<()>, connected: bool, detail: impl Into<String>) {
    if let Ok(mut s) = status.lock() {
        s.connected = connected;
        s.detail = detail.into();
    }
    let _ = on_update.send(());
}

fn sha256_b64(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    B64.encode(hasher.finalize())
}

fn obs_connect(cfg: &ObsSettings) -> Result<(WsClient, String), String> {
    let url = format!("ws://{}:{}", cfg.host.trim(), cfg.port);
    let (mut ws, _resp) = connect(&url).map_err(|e| format!("No se pudo conectar a OBS ({url}): {e}"))?;

    if let MaybeTlsStream::Plain(ref s) = ws.get_ref() {
        let _ = s.set_read_timeout(Some(Duration::from_secs(4)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(4)));
    }

    // 1. Leer Hello (op: 0)
    let hello_msg = ws.read().map_err(|e| format!("Sin saludo de OBS: {e}"))?;
    let hello: Value = serde_json::from_str(hello_msg.to_text().map_err(|_| "Hello no texto")?)
        .map_err(|e| format!("JSON Hello inválido: {e}"))?;
    let obs_ver = hello
        .pointer("/d/obsStudioVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string();
    let rpc_ver = hello
        .pointer("/d/rpcVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(1);

    let mut identify = json!({
        "op": 1,
        "d": {
            "rpcVersion": rpc_ver,
            "eventSubscriptions": 0
        }
    });

    if let Some(auth) = hello.pointer("/d/authentication") {
        let challenge = auth.get("challenge").and_then(|v| v.as_str()).unwrap_or("");
        let salt = auth.get("salt").and_then(|v| v.as_str()).unwrap_or("");
        if !challenge.is_empty() && !salt.is_empty() {
            let secret = sha256_b64(&format!("{}{}", cfg.password, salt));
            let auth_str = sha256_b64(&format!("{secret}{challenge}"));
            identify["d"]["authentication"] = Value::String(auth_str);
        }
    }

    ws.send(Message::Text(identify.to_string().into()))
        .map_err(|e| format!("Error enviando Identify: {e}"))?;

    // 2. Leer Identified (op: 2)
    let id_msg = ws.read().map_err(|e| format!("Error autenticando con OBS: {e}"))?;
    let id_val: Value = serde_json::from_str(id_msg.to_text().map_err(|_| "Identified no texto")?)
        .map_err(|e| format!("JSON Identified inválido: {e}"))?;
    if id_val.get("op").and_then(|v| v.as_u64()) != Some(2) {
        return Err("Autenticación rechazada por OBS WebSocket.".into());
    }

    Ok((ws, obs_ver))
}

fn obs_request(ws: &mut WsClient, req_type: &str, data: Value) -> Result<Value, String> {
    let req_id = format!("sd-{}", std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0));
    let payload = json!({
        "op": 6,
        "d": {
            "requestType": req_type,
            "requestId": req_id,
            "requestData": data
        }
    });
    ws.send(Message::Text(payload.to_string().into()))
        .map_err(|e| format!("Error enviando {req_type}: {e}"))?;

    loop {
        let msg = ws.read().map_err(|e| format!("Error leyendo respuesta {req_type}: {e}"))?;
        if let Message::Ping(p) = msg {
            let _ = ws.send(Message::Pong(p));
            continue;
        }
        if !msg.is_text() {
            continue;
        }
        let val: Value = serde_json::from_str(msg.to_text().unwrap_or("{}"))
            .map_err(|e| format!("Respuesta JSON inválida: {e}"))?;
        if val.get("op").and_then(|v| v.as_u64()) != Some(7) {
            continue;
        }
        let ok = val
            .pointer("/d/requestStatus/result")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !ok {
            let comment = val
                .pointer("/d/requestStatus/comment")
                .and_then(|v| v.as_str())
                .unwrap_or("Operación rechazada por OBS");
            return Err(comment.to_string());
        }
        return Ok(val.pointer("/d/responseData").cloned().unwrap_or(Value::Null));
    }
}

fn refresh_meta(ws: &mut WsClient, status: &Arc<Mutex<ObsStatus>>, on_update: &Sender<()>) {
    let mut scenes = Vec::new();
    if let Ok(resp) = obs_request(ws, "GetSceneList", json!({})) {
        if let Some(arr) = resp.get("scenes").and_then(|v| v.as_array()) {
            for item in arr.iter().rev() {
                if let Some(name) = item.get("sceneName").and_then(|v| v.as_str()) {
                    scenes.push(name.to_string());
                }
            }
        }
    }
    let mut inputs = Vec::new();
    if let Ok(resp) = obs_request(ws, "GetInputList", json!({})) {
        if let Some(arr) = resp.get("inputs").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(name) = item.get("inputName").and_then(|v| v.as_str()) {
                    inputs.push(name.to_string());
                }
            }
        }
    }
    if let Ok(mut s) = status.lock() {
        s.scenes = scenes;
        s.inputs = inputs;
    }
    let _ = on_update.send(());
}

fn execute_obs_action(ws: &mut WsClient, req: &ObsRequest) -> Result<String, String> {
    match req.action.as_str() {
        "start_recording" => {
            obs_request(ws, "StartRecord", json!({}))?;
            Ok("OBS: grabación iniciada.".into())
        }
        "stop_recording" => {
            obs_request(ws, "StopRecord", json!({}))?;
            Ok("OBS: grabación detenida.".into())
        }
        "toggle_recording" => {
            let r = obs_request(ws, "ToggleRecord", json!({}))?;
            let active = r.get("outputActive").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(if active { "OBS: grabación iniciada." } else { "OBS: grabación detenida." }.into())
        }
        "toggle_pause" => {
            let r = obs_request(ws, "ToggleRecordPause", json!({}))?;
            let paused = r.get("outputPaused").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(if paused { "OBS: grabación pausada." } else { "OBS: grabación reanudada." }.into())
        }
        "toggle_mic" => {
            let name = req.input.trim();
            if name.is_empty() {
                return Err("Indica el nombre de la fuente de micrófono.".into());
            }
            let r = obs_request(ws, "ToggleInputMute", json!({ "inputName": name }))?;
            let muted = r.get("inputMuted").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(format!("OBS: «{name}» {}.", if muted { "silenciado" } else { "activado" }))
        }
        "mute_mic" => {
            let name = req.input.trim();
            obs_request(ws, "SetInputMute", json!({ "inputName": name, "inputMuted": true }))?;
            Ok(format!("OBS: «{name}» silenciado."))
        }
        "unmute_mic" => {
            let name = req.input.trim();
            obs_request(ws, "SetInputMute", json!({ "inputName": name, "inputMuted": false }))?;
            Ok(format!("OBS: «{name}» activado."))
        }
        "next_scene" | "prev_scene" => {
            let list = obs_request(ws, "GetSceneList", json!({}))?;
            let current = list.get("currentProgramSceneName").and_then(|v| v.as_str()).unwrap_or("");
            let scenes: Vec<String> = list
                .get("scenes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .rev()
                        .filter_map(|i| i.get("sceneName").and_then(|s| s.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if scenes.is_empty() {
                return Err("OBS no tiene escenas.".into());
            }
            let idx = scenes.iter().position(|s| s == current).unwrap_or(0);
            let next_idx = if req.action == "next_scene" {
                (idx + 1) % scenes.len()
            } else {
                (idx + scenes.len() - 1) % scenes.len()
            };
            let target = &scenes[next_idx];
            obs_request(ws, "SetCurrentProgramScene", json!({ "sceneName": target }))?;
            Ok(format!("OBS: escena «{target}»."))
        }
        "set_scene" => {
            let target = req.scene.trim();
            if target.is_empty() {
                return Err("Indica el nombre de la escena.".into());
            }
            obs_request(ws, "SetCurrentProgramScene", json!({ "sceneName": target }))?;
            Ok(format!("OBS: escena «{target}»."))
        }
        "toggle_source" => {
            let scene = req.scene.trim();
            let source = req.source.trim();
            if scene.is_empty() || source.is_empty() {
                return Err("Indica la escena y la fuente.".into());
            }
            let items = obs_request(ws, "GetSceneItemList", json!({ "sceneName": scene }))?;
            let item = items
                .get("sceneItems")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|i| i.get("sourceName").and_then(|s| s.as_str()) == Some(source))
                })
                .ok_or_else(|| format!("No se encontró «{source}» en «{scene}»."))?;
            let id = item.get("sceneItemId").and_then(|v| v.as_i64()).ok_or("Sin sceneItemId")?;
            let enabled = item.get("sceneItemEnabled").and_then(|v| v.as_bool()).unwrap_or(false);
            obs_request(
                ws,
                "SetSceneItemEnabled",
                json!({ "sceneName": scene, "sceneItemId": id, "sceneItemEnabled": !enabled }),
            )?;
            Ok(format!("OBS: «{source}» {}.", if !enabled { "visible" } else { "oculta" }))
        }
        "start_stream" => {
            obs_request(ws, "StartStream", json!({}))?;
            Ok("OBS: transmisión iniciada.".into())
        }
        "stop_stream" => {
            obs_request(ws, "StopStream", json!({}))?;
            Ok("OBS: transmisión detenida.".into())
        }
        "toggle_stream" => {
            let r = obs_request(ws, "ToggleStream", json!({}))?;
            let active = r.get("outputActive").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(if active { "OBS: stream iniciado." } else { "OBS: stream detenido." }.into())
        }
        "save_replay_buffer" => {
            obs_request(ws, "SaveReplayBuffer", json!({}))?;
            Ok("OBS: repetición guardada.".into())
        }
        "toggle_replay_buffer" => {
            let r = obs_request(ws, "ToggleReplayBuffer", json!({}))?;
            let active = r.get("outputActive").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(if active { "OBS: búfer repetición activo." } else { "OBS: búfer repetición detenido." }.into())
        }
        other => Err(format!("Acción de OBS desconocida: {other}")),
    }
}

fn run_obs_loop(
    mut cfg: ObsSettings,
    status: Arc<Mutex<ObsStatus>>,
    req_rx: Receiver<ObsCmd>,
    on_update: Sender<()>,
) {
    let mut ws: Option<WsClient> = None;

    loop {
        if ws.is_none() {
            match obs_connect(&cfg) {
                Ok((mut client, ver)) => {
                    logger::info("obs", &format!("Conectado a OBS {ver} ({}:{})", cfg.host, cfg.port));
                    if let Ok(mut s) = status.lock() {
                        s.version = ver.clone();
                    }
                    set_status(&status, &on_update, true, format!("OBS {ver} conectado"));
                    refresh_meta(&mut client, &status, &on_update);
                    ws = Some(client);
                }
                Err(e) => {
                    set_status(&status, &on_update, false, "OBS desconectado");
                    logger::warn("obs", &e);
                    match req_rx.recv_timeout(Duration::from_secs(3)) {
                        Ok(ObsCmd::Stop) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                        Ok(ObsCmd::Reconnect(new_cfg)) => {
                            cfg = new_cfg;
                            continue;
                        }
                        Ok(ObsCmd::Action(req)) => {
                            let _ = req.reply.send(Err("OBS no está conectado. Ábrelo e inténtalo de nuevo.".into()));
                        }
                        Ok(ObsCmd::RefreshMeta) | Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                    }
                    continue;
                }
            }
        }

        match req_rx.recv_timeout(Duration::from_secs(4)) {
            Ok(ObsCmd::Stop) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            Ok(ObsCmd::Reconnect(new_cfg)) => {
                cfg = new_cfg;
                ws = None;
                continue;
            }
            Ok(ObsCmd::RefreshMeta) => {
                if let Some(ref mut client) = ws {
                    refresh_meta(client, &status, &on_update);
                }
            }
            Ok(ObsCmd::Action(req)) => {
                let res = if let Some(ref mut client) = ws {
                    execute_obs_action(client, &req)
                } else {
                    Err("OBS desconectado.".into())
                };
                if let Err(ref e) = res {
                    if e.contains("Error leyendo") || e.contains("Error enviando") {
                        ws = None;
                        set_status(&status, &on_update, false, "OBS desconectado");
                    }
                }
                let _ = req.reply.send(res);
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                // Keepalive ligero: comprobar conexión sin bloquear
                if let Some(ref mut client) = ws {
                    if obs_request(client, "GetVersion", json!({})).is_err() {
                        ws = None;
                        set_status(&status, &on_update, false, "OBS desconectado");
                    }
                }
            }
        }
    }
}
