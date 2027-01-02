use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};
use std::thread;

use studio_schema::{AppToTestbenchMessage, TestbenchToAppMessage};
use tracing::warn;

/// Non-blocking receiver for JSON-lines IPC commands sent by `studio-testbench` over `stdin`.
#[derive(Clone, Default)]
pub struct IpcReceiver {
    queue: Arc<Mutex<VecDeque<TestbenchToAppMessage>>>,
}

impl IpcReceiver {
    #[must_use]
    pub fn spawn_stdin_reader() -> Self {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let worker_queue = Arc::clone(&queue);
        let _ = thread::Builder::new()
            .name("studio-app-ipc-stdin".to_owned())
            .spawn(move || {
                let stdin = io::stdin();
                for line_result in stdin.lock().lines() {
                    match line_result {
                        Ok(line) => {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            match serde_json::from_str::<TestbenchToAppMessage>(trimmed) {
                                Ok(msg) => {
                                    if let Ok(mut q) = worker_queue.lock() {
                                        q.push_back(msg);
                                    }
                                }
                                Err(err) => {
                                    warn!("Invalid IPC message from testbench: {err}");
                                    emit_ipc_message(&AppToTestbenchMessage::Error {
                                        message: format!("Invalid IPC JSON: {err}"),
                                    });
                                }
                            }
                        }
                        Err(err) => {
                            warn!("IPC stdin closed with error: {err}");
                            break;
                        }
                    }
                }
                // Closing stdin from testbench shuts down the studio window cleanly.
                if let Ok(mut q) = worker_queue.lock() {
                    q.push_back(TestbenchToAppMessage::Shutdown);
                }
            });
        Self { queue }
    }

    #[must_use]
    pub fn drain_all(&self) -> Vec<TestbenchToAppMessage> {
        match self.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// Writes one JSON line to `stdout` and flushes immediately.
/// All operational logs go to `stderr` so `stdout` stays strictly reserved for IPC frames.
pub fn emit_ipc_message(msg: &AppToTestbenchMessage) {
    let Ok(line) = serde_json::to_string(msg) else {
        return;
    };
    let mut stdout = io::stdout().lock();
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
}
