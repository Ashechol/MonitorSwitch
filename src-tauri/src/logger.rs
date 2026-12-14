use chrono::Local;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_IN_MEMORY_LOGS: usize = 300;
const MAX_LOG_FILE_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

#[derive(Clone)]
pub struct AppLogger {
    inner: Arc<Mutex<LoggerInner>>,
}

struct LoggerInner {
    entries: VecDeque<LogEntry>,
    log_path: Option<PathBuf>,
}

impl AppLogger {
    pub fn new(log_path: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LoggerInner {
                entries: VecDeque::with_capacity(MAX_IN_MEMORY_LOGS),
                log_path,
            })),
        }
    }

    pub fn info(&self, msg: impl Into<String>) {
        self.write("INFO", msg.into());
    }

    pub fn warn(&self, msg: impl Into<String>) {
        self.write("WARN", msg.into());
    }

    pub fn error(&self, msg: impl Into<String>) {
        self.write("ERROR", msg.into());
    }

    fn write(&self, level: &str, message: String) {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let entry = LogEntry {
            timestamp: ts.clone(),
            level: level.to_string(),
            message: message.clone(),
        };

        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };

        if guard.entries.len() >= MAX_IN_MEMORY_LOGS {
            guard.entries.pop_front();
        }
        guard.entries.push_back(entry);

        if let Some(ref path) = guard.log_path {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(meta) = fs::metadata(path) {
                if meta.len() > MAX_LOG_FILE_BYTES {
                    let backup = path.with_extension("log.old");
                    let _ = fs::remove_file(&backup);
                    let _ = fs::rename(path, backup);
                }
            }
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(file, "[{}] [{}] {}", ts, level, message);
            }
        }
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.inner
            .lock()
            .map(|g| g.entries.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.entries.clear();
        }
    }

    pub fn log_file_path(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.log_path.as_ref().map(|p| p.display().to_string()))
    }
}
