use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub fn init(path: PathBuf) {
    if let Ok(mut p) = LOG_PATH.lock() {
        *p = Some(path);
    }
}

fn stamp() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64 + 8 * 3600; // 本地时区（CST）
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    format!("{:02}:{:02}:{:02}", h, m, s)
}

pub fn out(msg: String) {
    let line = format!("{} {}", stamp(), msg);
    let _guard = WRITE_LOCK.lock();
    println!("{}", line);
    use std::io::Write as _;
    let _ = std::io::stdout().flush();
    let path = LOG_PATH.lock().ok().and_then(|p| p.clone());
    if let Some(path) = path {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{}", line);
        }
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::out(format!($($arg)*)) };
}
