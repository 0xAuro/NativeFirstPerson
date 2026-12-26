use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

static PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn init_beside_module(module: usize) {
    let path = PATH.get_or_init(|| {
        crate::module_file_path(module)
            .and_then(|p| crate::plugin_dir_from_module_path(&p))
            .map_or_else(
                || PathBuf::from("NativeFirstPerson.log"),
                |dir| dir.join("NativeFirstPerson.log"),
            )
    });
    let _guard = LOG_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path);
}

pub fn line(msg: &str) {
    let Some(path) = PATH.get() else {
        return;
    };
    let _guard = LOG_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}
