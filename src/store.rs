//! Saving and loading JSON files without ever losing them.
//!
//! - Writes go to `<file>.tmp` first and are renamed over the real file, so a
//!   crash mid-write leaves the old file whole.
//! - The previous version is kept as `<file>.bak`.
//! - A file that won't parse falls back to the `.bak`. If that fails too, the
//!   broken file is moved aside (`<file>.damaged-<unix time>`) so the next save
//!   can't overwrite it, and the caller is told so it can tell the player.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// What loading found.
#[derive(Debug, PartialEq)]
pub enum Loaded<T> {
    /// The file was fine, or there was no file yet.
    Ok(T),
    /// The file was damaged; this came from the backup.
    FromBackup(T),
    /// The file and its backup were damaged. The file was moved to this path;
    /// the value is the default.
    Damaged(T, PathBuf),
}

impl<T> Loaded<T> {
    pub fn value(self) -> T {
        match self {
            Loaded::Ok(v) | Loaded::FromBackup(v) | Loaded::Damaged(v, _) => v,
        }
    }

    /// One line for the player, when something went wrong.
    pub fn notice(&self, what: &str) -> Option<String> {
        match self {
            Loaded::Ok(_) => None,
            Loaded::FromBackup(_) => Some(format!("Your {what} file was damaged; restored the last good copy")),
            Loaded::Damaged(_, p) => Some(format!("Your {what} file was damaged; kept it at {}", p.display())),
        }
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

pub fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

fn parse<T: DeserializeOwned>(path: &Path) -> Option<Result<T, ()>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).map_err(|_| ()))
}

/// Loads `path`, falling back to its backup.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> Loaded<T> {
    match parse(path) {
        None => match parse(&backup_path(path)) {
            // The main file is missing but a backup exists (a crash between
            // the two renames of a save): use it.
            Some(Ok(v)) => Loaded::Ok(v),
            _ => Loaded::Ok(T::default()),
        },
        Some(Ok(v)) => Loaded::Ok(v),
        Some(Err(())) => {
            if let Some(Ok(v)) = parse(&backup_path(path)) {
                return Loaded::FromBackup(v);
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let aside = with_suffix(path, &format!(".damaged-{stamp}"));
            match std::fs::rename(path, &aside) {
                Ok(()) => Loaded::Damaged(T::default(), aside),
                // Can't move it: still report it, the save will try again.
                Err(_) => Loaded::Damaged(T::default(), path.to_owned()),
            }
        }
    }
}

/// Writes `bytes` to `path` safely, keeping the old file as the backup.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = with_suffix(path, ".tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    // Only a file that parses becomes the backup, so a damaged file never
    // replaces a good backup.
    if path.exists() && std::fs::read(path).is_ok_and(|b| serde_json::from_slice::<serde::de::IgnoredAny>(&b).is_ok()) {
        std::fs::rename(path, backup_path(path))?;
    }
    std::fs::rename(&tmp, path)
}

/// `write` for a value, pretty-printed.
pub fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    write(path, serde_json::to_string_pretty(value)?.as_bytes())
}

/// Writes a file that wasn't there, never over another one: `name.ext`, else
/// `name (2).ext` and so on. Returns where it went.
pub fn write_new(dir: &Path, name: &str, ext: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let mut n = 1;
    loop {
        let path = dir.join(if n == 1 { format!("{name}.{ext}") } else { format!("{name} ({n}).{ext}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|()| file.sync_all());
                if let Err(e) = written {
                    // Half a file would pass for a whole one. It's ours: just made.
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}
