use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

static PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init_beside_module(module: usize) {
    let _ = PATH.get_or_init(|| {
        crate::module_file_path(module).map_or_else(
            || PathBuf::from("NativeFirstPerson.log"),
            |path| path.with_file_name("NativeFirstPerson.log"),
        )
    });
}

pub fn line(msg: &str) {
    let Some(path) = PATH.get() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}
