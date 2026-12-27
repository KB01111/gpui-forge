//! On-demand native sandbox build: exports the generated Rust into
//! `.gpui-forge/sandbox/` and streams `cargo check` / `cargo run` output.

use crate::settings::app_local_data_dir;
use crate::state::{BottomTab, ForgeApp};
use forge_codegen::write_sandbox;
use forge_core::project::SANDBOX_DIR;
use gpui_kit::*;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use tokio::io::AsyncBufReadExt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SandboxMode {
    Check,
    Run,
}

impl SandboxMode {
    pub fn cargo_arg(&self) -> &'static str {
        match self {
            SandboxMode::Check => "check",
            SandboxMode::Run => "run",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            SandboxMode::Check => "Check Rust",
            SandboxMode::Run => "Run Sandbox",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SandboxStatus {
    Idle,
    Running,
    Succeeded,
    Failed,
}

pub enum SandboxMessage {
    Line(String),
    Finished { success: bool, code: Option<i32> },
}

pub struct SandboxState {
    pub status: SandboxStatus,
    pub mode: Option<SandboxMode>,
    pub logs: Vec<String>,
    pub rx: Option<Receiver<SandboxMessage>>,
    pub started: Option<Instant>,
    pub finished: Option<Instant>,
    pub exit_code: Option<i32>,
    pub sandbox_dir: Option<PathBuf>,
}

impl SandboxState {
    pub fn new() -> Self {
        Self {
            status: SandboxStatus::Idle,
            mode: None,
            logs: Vec::new(),
            rx: None,
            started: None,
            finished: None,
            exit_code: None,
            sandbox_dir: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.status == SandboxStatus::Running
    }

    pub fn status_label(&self) -> String {
        match self.status {
            SandboxStatus::Idle => "Not run yet".to_string(),
            SandboxStatus::Running => {
                let label = self.mode.map(|m| m.label()).unwrap_or("Sandbox");
                match self.started {
                    Some(started) => format!(
                        "{label} running… {}s",
                        started.elapsed().as_secs()
                    ),
                    None => format!("{label} running…"),
                }
            }
            SandboxStatus::Succeeded => {
                let label = self.mode.map(|m| m.label()).unwrap_or("Sandbox");
                let secs = self
                    .started
                    .zip(self.finished)
                    .map(|(a, b)| b.duration_since(a).as_secs_f32())
                    .unwrap_or(0.0);
                format!("{label} succeeded in {secs:.1}s")
            }
            SandboxStatus::Failed => {
                let label = self.mode.map(|m| m.label()).unwrap_or("Sandbox");
                match self.exit_code {
                    Some(code) => format!("{label} failed (exit code {code})"),
                    None => format!("{label} failed"),
                }
            }
        }
    }
}

const MAX_LOG_LINES: usize = 4000;

impl ForgeApp {
    pub fn run_sandbox(&mut self, mode: SandboxMode, cx: &mut Context<Self>) {
        if self.sandbox.is_running() {
            self.toast_info("A sandbox build is already running", cx);
            return;
        }
        let dir = self.project.root.join(SANDBOX_DIR);
        // Remove stale generated modules so renamed components do not linger.
        let _ = std::fs::remove_dir_all(dir.join("src").join("generated"));
        let written = match write_sandbox(&dir, &self.project.components, &self.project.tokens) {
            Ok(written) => written,
            Err(err) => {
                self.toast_error(format!("Could not write sandbox project: {err}"), cx);
                return;
            }
        };
        let manifest = dir.join("Cargo.toml");
        let target_dir = app_local_data_dir().join("sandbox-target");
        let sandbox_dir = dir.clone();
        let (tx, rx) = std::sync::mpsc::channel::<SandboxMessage>();
        let started = Instant::now();

        self.sandbox = SandboxState::new();
        self.sandbox.status = SandboxStatus::Running;
        self.sandbox.mode = Some(mode);
        self.sandbox.rx = Some(rx);
        self.sandbox.started = Some(started);
        self.sandbox.sandbox_dir = Some(sandbox_dir.clone());
        self.sandbox.logs.push(format!(
            "$ cargo {} --manifest-path {} ({} exported files)",
            mode.cargo_arg(),
            manifest.display(),
            written.len()
        ));
        if mode == SandboxMode::Run {
            self.sandbox.logs.push(
                "Building and launching the standalone native app window. Close that window to finish."
                    .to_string(),
            );
        }

        std::thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(err) => {
                    let _ = tx.send(SandboxMessage::Line(format!(
                        "Failed to start async runtime: {err}"
                    )));
                    let _ = tx.send(SandboxMessage::Finished {
                        success: false,
                        code: None,
                    });
                    return;
                }
            };
            runtime.block_on(async move {
                let mut command = tokio::process::Command::new("cargo");
                command
                    .arg(mode.cargo_arg())
                    .arg("--manifest-path")
                    .arg(&manifest)
                    .arg("--color")
                    .arg("never");
                command.current_dir(&sandbox_dir);
                command.env("CARGO_TARGET_DIR", &target_dir);
                command.stdout(Stdio::piped()).stderr(Stdio::piped());
                let mut child = match command.spawn() {
                    Ok(child) => child,
                    Err(err) => {
                        let _ = tx.send(SandboxMessage::Line(format!(
                            "Failed to start `cargo`: {err}. Make sure the Rust toolchain is installed and on PATH."
                        )));
                        let _ = tx.send(SandboxMessage::Finished {
                            success: false,
                            code: None,
                        });
                        return;
                    }
                };
                let stdout = child.stdout.take();
                let stderr = child.stderr.take();
                let tx_out = tx.clone();
                let out_task = tokio::spawn(async move {
                    if let Some(stdout) = stdout {
                        let reader = tokio::io::BufReader::new(stdout);
                        let mut lines = reader.lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            let _ = tx_out.send(SandboxMessage::Line(line));
                        }
                    }
                });
                let tx_err = tx.clone();
                let err_task = tokio::spawn(async move {
                    if let Some(stderr) = stderr {
                        let reader = tokio::io::BufReader::new(stderr);
                        let mut lines = reader.lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            let _ = tx_err.send(SandboxMessage::Line(line));
                        }
                    }
                });
                let status = child.wait().await;
                let _ = out_task.await;
                let _ = err_task.await;
                let success = status.as_ref().map(|s| s.success()).unwrap_or(false);
                let code = status.ok().and_then(|s| s.code());
                let _ = tx.send(SandboxMessage::Finished { success, code });
            });
        });

        self.bottom_tab = BottomTab::Problems;
        self.bottom_collapsed = false;
        cx.notify();
    }

    pub fn poll_sandbox(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut finished: Option<(bool, Option<i32>)> = None;
        if let Some(rx) = &self.sandbox.rx {
            loop {
                match rx.try_recv() {
                    Ok(SandboxMessage::Line(line)) => {
                        self.sandbox.logs.push(line);
                        if self.sandbox.logs.len() > MAX_LOG_LINES {
                            let overflow = self.sandbox.logs.len() - MAX_LOG_LINES;
                            self.sandbox.logs.drain(0..overflow);
                        }
                        changed = true;
                    }
                    Ok(SandboxMessage::Finished { success, code }) => {
                        finished = Some((success, code));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        finished = Some((false, None));
                        break;
                    }
                }
            }
        }
        if let Some((success, code)) = finished {
            self.sandbox.rx = None;
            self.sandbox.status = if success {
                SandboxStatus::Succeeded
            } else {
                SandboxStatus::Failed
            };
            self.sandbox.exit_code = code;
            self.sandbox.finished = Some(Instant::now());
            let verb = self.sandbox.mode.map(|m| m.label()).unwrap_or("Sandbox");
            if success {
                self.toast_success(format!("{verb}: finished successfully"), cx);
            } else {
                self.toast_error(
                    format!(
                        "{verb}: failed{}",
                        code.map(|c| format!(" (exit code {c})")).unwrap_or_default()
                    ),
                    cx,
                );
            }
            changed = true;
        }
        // While running, keep elapsed-second status fresh.
        if self.sandbox.status == SandboxStatus::Running {
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    #[allow(dead_code)]
    pub fn sandbox_snippet_status(&self) -> (usize, Duration) {
        let elapsed = self
            .sandbox
            .started
            .map(|started| started.elapsed())
            .unwrap_or_default();
        (self.sandbox.logs.len(), elapsed)
    }
}
