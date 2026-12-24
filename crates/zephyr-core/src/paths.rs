use std::env;
use std::path::PathBuf;

pub const DB_PATH_ENV: &str = "ZEPHYR_DB";

pub fn default_db_path() -> PathBuf {
    if let Some(path) = env::var_os(DB_PATH_ENV) {
        return PathBuf::from(path);
    }

    let data_dir = if cfg!(target_os = "windows") {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    } else if cfg!(target_os = "macos") {
        home_dir().join("Library/Application Support")
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".local/share"))
    };

    data_dir.join("zephyr").join("notes.db")
}

fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
