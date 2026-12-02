use crate::error::{ProviderError, ProviderErrorKind};
use crate::models::{HealthStatus, ProviderId, VoiceInfo};
use crate::providers::{SynthesizeChunkRequest, SynthesizeChunkResult, TtsProvider};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

pub fn default_edge_voices() -> Vec<VoiceInfo> {
    vec![
        VoiceInfo {
            id: "km-KH-SreymomNeural".into(),
            name: "Sreymom (Khmer, Female)".into(),
            locale: "km-KH".into(),
            gender: "Female".into(),
            provider: ProviderId::Edge,
        },
        VoiceInfo {
            id: "km-KH-PisethNeural".into(),
            name: "Piseth (Khmer, Male)".into(),
            locale: "km-KH".into(),
            gender: "Male".into(),
            provider: ProviderId::Edge,
        },
        VoiceInfo {
            id: "en-US-AriaNeural".into(),
            name: "Aria (English US, Female)".into(),
            locale: "en-US".into(),
            gender: "Female".into(),
            provider: ProviderId::Edge,
        },
        VoiceInfo {
            id: "en-US-GuyNeural".into(),
            name: "Guy (English US, Male)".into(),
            locale: "en-US".into(),
            gender: "Male".into(),
            provider: ProviderId::Edge,
        },
        VoiceInfo {
            id: "en-GB-SoniaNeural".into(),
            name: "Sonia (English UK, Female)".into(),
            locale: "en-GB".into(),
            gender: "Female".into(),
            provider: ProviderId::Edge,
        },
        VoiceInfo {
            id: "en-GB-RyanNeural".into(),
            name: "Ryan (English UK, Male)".into(),
            locale: "en-GB".into(),
            gender: "Male".into(),
            provider: ProviderId::Edge,
        },
    ]
}

#[derive(Debug, Clone)]
pub enum EdgeRunnerConfig {
    Binary(PathBuf),
    PythonScript { python: PathBuf, script: PathBuf },
    UvProject { dir: PathBuf },
}

impl EdgeRunnerConfig {
    /// Locate frozen sidecar binary next to executable or fall back to dev `uv` / `.venv` runner.
    pub fn auto_detect(workspace_root: Option<&PathBuf>) -> Self {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let candidate = if cfg!(windows) {
                    dir.join("swichy-edge-helper.exe")
                } else {
                    dir.join("swichy-edge-helper")
                };
                if candidate.exists() {
                    return Self::Binary(candidate);
                }
            }
        }
        if let Some(root) = workspace_root {
            let venv_py = if cfg!(windows) {
                root.join("sidecar/edge-helper/.venv/Scripts/python.exe")
            } else {
                root.join("sidecar/edge-helper/.venv/bin/python")
            };
            let script = root.join("sidecar/edge-helper/main.py");
            if venv_py.exists() && script.exists() {
                return Self::PythonScript {
                    python: venv_py,
                    script,
                };
            }
            let dir = root.join("sidecar/edge-helper");
            if dir.exists() {
                return Self::UvProject { dir };
            }
        }
        Self::Binary(PathBuf::from("swichy-edge-helper"))
    }
}

struct RunningChild {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

#[derive(Serialize)]
struct HelperRequest<'a> {
    id: &'a str,
    op: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rate: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pitch: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_path: Option<&'a str>,
}

#[derive(Deserialize)]
struct HelperVoice {
    id: String,
    name: String,
    locale: String,
    gender: String,
}

#[derive(Deserialize)]
struct HelperResponse {
    ok: bool,
    helper_version: Option<String>,
    edge_tts_version: Option<String>,
    voices: Option<Vec<HelperVoice>>,
    bytes: Option<u64>,
    error_kind: Option<String>,
    message: Option<String>,
}

pub struct EdgeProvider {
    config: EdgeRunnerConfig,
    process: Arc<Mutex<Option<RunningChild>>>,
    consecutive_blocks: AtomicU32,
}

impl EdgeProvider {
    pub fn new(config: EdgeRunnerConfig) -> Self {
        Self {
            config,
            process: Arc::new(Mutex::new(None)),
            consecutive_blocks: AtomicU32::new(0),
        }
    }

    async fn spawn_child(&self) -> Result<RunningChild, ProviderError> {
        let mut cmd = match &self.config {
            EdgeRunnerConfig::Binary(bin) => Command::new(bin),
            EdgeRunnerConfig::PythonScript { python, script } => {
                let mut c = Command::new(python);
                c.arg(script);
                c
            }
            EdgeRunnerConfig::UvProject { dir } => {
                let mut c = Command::new("uv");
                c.args(["run", "--directory"])
                    .arg(dir)
                    .args(["python", "main.py"]);
                c
            }
        };

        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|e| {
            ProviderError::new(
                ProviderErrorKind::HelperUnavailable,
                format!("Edge voices could not start: {e}"),
            )
        })?;

        let stdin = child.stdin.take().ok_or_else(|| {
            ProviderError::new(
                ProviderErrorKind::HelperUnavailable,
                "Edge helper stdin unavailable",
            )
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            ProviderError::new(
                ProviderErrorKind::HelperUnavailable,
                "Edge helper stdout unavailable",
            )
        })?;

        Ok(RunningChild {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    async fn send_once(&self, req_json: &str) -> Result<HelperResponse, ProviderError> {
        let mut guard = self.process.lock().await;
        if guard.is_none() {
            *guard = Some(self.spawn_child().await?);
        }

        let proc = guard.as_mut().unwrap();
        let write_res = async {
            proc.stdin.write_all(req_json.as_bytes()).await?;
            proc.stdin.write_all(b"\n").await?;
            proc.stdin.flush().await
        }
        .await;

        if let Err(e) = write_res {
            let _ = proc.child.kill().await;
            *guard = None;
            return Err(ProviderError::new(
                ProviderErrorKind::HelperUnavailable,
                format!("Failed writing to Edge helper: {e}"),
            ));
        }

        let mut line = String::new();
        match proc.stdout.read_line(&mut line).await {
            Ok(0) => {
                let _ = proc.child.kill().await;
                *guard = None;
                Err(ProviderError::new(
                    ProviderErrorKind::HelperUnavailable,
                    "Edge helper exited unexpectedly.",
                ))
            }
            Ok(_) => serde_json::from_str::<HelperResponse>(&line).map_err(|e| {
                ProviderError::new(
                    ProviderErrorKind::Other,
                    format!("Invalid JSON from Edge helper: {e}"),
                )
            }),
            Err(e) => {
                let _ = proc.child.kill().await;
                *guard = None;
                Err(ProviderError::new(
                    ProviderErrorKind::HelperUnavailable,
                    format!("Failed reading Edge helper: {e}"),
                ))
            }
        }
    }

    /// Send request, restarting helper once automatically if the process crashed/exited.
    async fn send_with_restart(&self, req: &HelperRequest<'_>) -> Result<HelperResponse, ProviderError> {
        let json = serde_json::to_string(req).expect("serialize helper request");
        match self.send_once(&json).await {
            Ok(resp) => Ok(resp),
            Err(err) if err.kind == ProviderErrorKind::HelperUnavailable => {
                // Automatic single restart
                self.send_once(&json).await
            }
            Err(err) => Err(err),
        }
    }

    fn map_helper_error(&self, resp: &HelperResponse) -> ProviderError {
        let msg = resp
            .message
            .clone()
            .unwrap_or_else(|| "Edge TTS error".to_string());
        let kind = match resp.error_kind.as_deref() {
            Some("no_audio") => ProviderErrorKind::EmptyAudio,
            Some("blocked") => {
                self.consecutive_blocks.fetch_add(1, Ordering::Relaxed);
                ProviderErrorKind::Blocked
            }
            Some("network") => ProviderErrorKind::Network,
            _ => ProviderErrorKind::Other,
        };
        if kind == ProviderErrorKind::Blocked && self.consecutive_blocks.load(Ordering::Relaxed) >= 2
        {
            return ProviderError::new(
                ProviderErrorKind::Blocked,
                "Edge voices are unavailable right now. An update may fix this.",
            );
        }
        ProviderError::new(kind, msg)
    }
}

#[async_trait]
impl TtsProvider for EdgeProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Edge
    }

    async fn health(&self) -> HealthStatus {
        let req = HelperRequest {
            id: "health",
            op: "health",
            text: None,
            voice: None,
            rate: None,
            pitch: None,
            volume: None,
            output_path: None,
        };
        match self.send_with_restart(&req).await {
            Ok(resp) if resp.ok => HealthStatus {
                ok: true,
                helper_version: resp.helper_version,
                edge_tts_version: resp.edge_tts_version,
                message: "Edge voices ready".to_string(),
            },
            Ok(resp) => HealthStatus {
                ok: false,
                helper_version: resp.helper_version,
                edge_tts_version: resp.edge_tts_version,
                message: resp
                    .message
                    .unwrap_or_else(|| "Edge helper reported an error".into()),
            },
            Err(e) => HealthStatus {
                ok: false,
                helper_version: None,
                edge_tts_version: None,
                message: e.message,
            },
        }
    }

    async fn list_voices(&self) -> Result<Vec<VoiceInfo>, ProviderError> {
        let req = HelperRequest {
            id: "voices",
            op: "list_voices",
            text: None,
            voice: None,
            rate: None,
            pitch: None,
            volume: None,
            output_path: None,
        };
        match self.send_with_restart(&req).await {
            Ok(resp) if resp.ok => {
                let mut list: Vec<VoiceInfo> = resp
                    .voices
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|v| v.locale.starts_with("km-") || v.locale.starts_with("en-"))
                    .map(|v| VoiceInfo {
                        id: v.id,
                        name: v.name,
                        locale: v.locale,
                        gender: v.gender,
                        provider: ProviderId::Edge,
                    })
                    .collect();
                if list.is_empty() {
                    list = default_edge_voices();
                }
                Ok(list)
            }
            _ => Ok(default_edge_voices()),
        }
    }

    async fn synthesize_chunk(
        &self,
        req: &SynthesizeChunkRequest,
    ) -> Result<SynthesizeChunkResult, ProviderError> {
        let out_str = req.output_path.to_string_lossy().to_string();
        let h_req = HelperRequest {
            id: "synth",
            op: "synthesize",
            text: Some(&req.text),
            voice: Some(&req.voice_id),
            rate: Some(req.params.rate.as_deref().unwrap_or("+0%")),
            pitch: Some(req.params.pitch.as_deref().unwrap_or("+0Hz")),
            volume: Some(req.params.volume.as_deref().unwrap_or("+0%")),
            output_path: Some(&out_str),
        };

        let resp = self.send_with_restart(&h_req).await?;
        if resp.ok {
            self.consecutive_blocks.store(0, Ordering::Relaxed);
            return Ok(SynthesizeChunkResult {
                output_path: req.output_path.clone(),
                bytes: resp.bytes.unwrap_or(0),
            });
        }

        let err = self.map_helper_error(&resp);
        // Retry once on fresh connection if NoAudioReceived
        if err.kind == ProviderErrorKind::EmptyAudio {
            {
                let mut guard = self.process.lock().await;
                if let Some(mut proc) = guard.take() {
                    let _ = proc.child.kill().await;
                }
            }
            let retry_resp = self.send_with_restart(&h_req).await?;
            if retry_resp.ok {
                self.consecutive_blocks.store(0, Ordering::Relaxed);
                return Ok(SynthesizeChunkResult {
                    output_path: req.output_path.clone(),
                    bytes: retry_resp.bytes.unwrap_or(0),
                });
            }
            return Err(self.map_helper_error(&retry_resp));
        }

        Err(err)
    }
}
