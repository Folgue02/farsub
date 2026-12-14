//! Standard folders per platform: the user's home, FarSub's config folder and its data
//! folder. Windows has no $HOME by default, so everything goes through here.
//!
//! | | config | data |
//! |---|---|---|
//! | Windows | `%APPDATA%\farsub` | `%LOCALAPPDATA%\farsub` |
//! | macOS, Linux | `$XDG_CONFIG_HOME/farsub` or `~/.config/farsub` | `$XDG_DATA_HOME/farsub` or `~/.local/share/farsub` |
//!
//! `FARSUB_CONFIG` (the config file) and `FARSUB_DATA` (the data folder) override them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn env(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// The user's home folder: $HOME, else (Windows) %USERPROFILE% or %HOMEDRIVE%%HOMEPATH%.
pub fn home_dir() -> Option<PathBuf> {
    home_with(&env)
}

/// FarSub's config folder (not created here).
pub fn config_dir() -> Option<PathBuf> {
    config_with(cfg!(windows), &env)
}

/// FarSub's data folder: installed servers, grammars, logs, workspaces (not created here).
pub fn data_dir() -> Option<PathBuf> {
    data_with(cfg!(windows), &env)
}

/// `~/rest` (or `~`) with the home folder filled in.
pub fn expand_tilde(s: &str) -> Option<PathBuf> {
    if s == "~" {
        return home_dir();
    }
    let rest = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\"))?;
    Some(home_dir()?.join(rest))
}

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

fn home_with(var: Env) -> Option<PathBuf> {
    if let Some(h) = var("HOME").or_else(|| var("USERPROFILE")) {
        return Some(PathBuf::from(h));
    }
    let (mut d, p) = (var("HOMEDRIVE")?, var("HOMEPATH")?);
    d.push(p);
    Some(PathBuf::from(d))
}

fn config_with(windows: bool, var: Env) -> Option<PathBuf> {
    if windows {
        return var("APPDATA")
            .map(PathBuf::from)
            .or_else(|| home_with(var).map(|h| h.join("AppData").join("Roaming")))
            .map(|b| b.join("farsub"));
    }
    var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home_with(var).map(|h| h.join(".config")))
        .map(|b| b.join("farsub"))
}

fn data_with(windows: bool, var: Env) -> Option<PathBuf> {
    if let Some(x) = var("FARSUB_DATA") {
        return Some(PathBuf::from(x));
    }
    if windows {
        return var("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| home_with(var).map(|h| h.join("AppData").join("Local")))
            .map(|b| b.join("farsub"));
    }
    var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home_with(var).map(|h| h.join(".local").join("share")))
        .map(|b| b.join("farsub"))
}

/// `Path::canonicalize` without Windows' verbatim prefix: there it returns `\\?\C:\…`
/// (and `\\?\UNC\server\share\…`), which shells and other programs show or handle
/// badly (PowerShell's prompt becomes `Microsoft.PowerShell.Core\FileSystem::\\?\C:\…`).
/// Paths too long for the plain form keep the prefix.
pub fn canonical(p: &Path) -> std::io::Result<PathBuf> {
    let c = p.canonicalize()?;
    if cfg!(windows) {
        if let Some(s) = c.to_str().and_then(strip_verbatim) {
            return Ok(PathBuf::from(s));
        }
    }
    Ok(c)
}

/// `\\?\C:\x` → `C:\x`, `\\?\UNC\srv\x` → `\\srv\x`; None when there's nothing to strip
/// or the result would pass Windows' 260-character limit.
fn strip_verbatim(s: &str) -> Option<String> {
    let rest = s.strip_prefix(r"\\?\")?;
    let plain = if let Some(unc) = rest.strip_prefix(r"UNC\") {
        format!(r"\\{unc}")
    } else {
        let b = rest.as_bytes();
        if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
            return None;
        }
        rest.to_string()
    };
    (plain.len() < 260).then_some(plain)
}

/// This program, to start another copy of it (a new window, the background launch).
pub fn own_exe() -> PathBuf {
    match std::env::current_exe() {
        Ok(p) => live_exe(p),
        Err(_) => "farsub".into(),
    }
}

/// On Linux, once the binary is replaced while it runs (an upgrade, `cargo install`),
/// its path reads "/…/farsub (deleted)", which can't be started. The new binary at the
/// same place is what to start; with none there, whatever `farsub` is on PATH.
fn live_exe(p: PathBuf) -> PathBuf {
    if p.exists() {
        return p;
    }
    if let Some(s) = p.to_str()
        && let Some(orig) = s.strip_suffix(" (deleted)")
        && Path::new(orig).is_file()
    {
        return orig.into();
    }
    "farsub".into()
}

/// The start of the names of the files that carry piped-in text (`farsub -`) to the
/// background copy of FarSub.
pub const STDIN_FILE_PREFIX: &str = "farsub-stdin-";

/// Write piped-in text for the background copy: a new file only the user can read, in
/// `$XDG_RUNTIME_DIR` (private to the user) when there is one, else the temp folder.
/// The name can't be guessed ahead and an existing file (or a link someone planted) is
/// never written through.
pub fn write_stdin_file(text: &str) -> std::io::Result<PathBuf> {
    let dir = env("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| cfg!(unix) && d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let mut last = None;
    for attempt in 0..8u32 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let name = format!(
            "{STDIN_FILE_PREFIX}{}-{nanos:09}{attempt}.txt",
            std::process::id()
        );
        match write_new_private(&dir.join(&name), text) {
            Ok(()) => return Ok(dir.join(name)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no free name")))
}

/// Create `path` (failing if anything is there already, a link included), readable and
/// writable by the user only, and write `text` to it.
fn write_new_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(text.as_bytes())?;
    f.flush()
}

/// A file `write_stdin_file` made (by its name), which the background copy may delete
/// after reading it; any other path given as `--stdin-file` is left alone.
pub fn is_stdin_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(STDIN_FILE_PREFIX) && n.ends_with(".txt"))
}

#[cfg(test)]
mod tests {
    /// Piped-in text goes to a new file only the user can read; an existing file or a
    /// planted link is never written through.
    #[test]
    fn stdin_files_are_new_and_private() {
        let f = super::write_stdin_file("piped text").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "piped text");
        assert!(super::is_stdin_file(&f));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&f).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            // A link planted at the name: refused, its target untouched.
            let target = f.with_extension("target");
            std::fs::write(&target, "keep").unwrap();
            let link = f.with_extension("link.txt");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(super::write_new_private(&link, "evil").is_err());
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
            let _ = std::fs::remove_file(&link);
            let _ = std::fs::remove_file(&target);
        }
        assert!(
            super::write_new_private(&f, "again").is_err(),
            "existing file"
        );
        let _ = std::fs::remove_file(&f);
        assert!(!super::is_stdin_file(std::path::Path::new(
            "/home/me/notes.txt"
        )));
    }

    /// A binary replaced while running: start the one now at its path, else the one on
    /// PATH.
    #[test]
    fn replaced_binary_starts_the_new_one() {
        let d = std::env::temp_dir().join(format!("farsub-exe-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let new = d.join("farsub");
        std::fs::write(&new, "").unwrap();
        let deleted = std::path::PathBuf::from(format!("{} (deleted)", new.display()));
        assert_eq!(super::live_exe(new.clone()), new);
        assert_eq!(super::live_exe(deleted), new);
        let gone = d.join("gone (deleted)");
        assert_eq!(super::live_exe(gone), std::path::PathBuf::from("farsub"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verbatim_prefixes_are_stripped() {
        use super::strip_verbatim as s;
        assert_eq!(s(r"\\?\C:\Users\ana\proj").as_deref(), Some(r"C:\Users\ana\proj"));
        assert_eq!(s(r"\\?\UNC\srv\share\x").as_deref(), Some(r"\\srv\share\x"));
        assert_eq!(s(r"C:\plain"), None);
        assert_eq!(s(r"\\?\Volume{abc}\x"), None);
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(s(&long), None, "too long for the plain form");
    }

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let m: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| m.iter().find(|(n, _)| n == k).map(|(_, v)| v.into())
    }

    #[test]
    fn windows_folders_without_home() {
        // A stock Windows session: no HOME, only the Windows variables.
        let w = vars(&[
            ("USERPROFILE", r"C:\Users\ana"),
            ("APPDATA", r"C:\Users\ana\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\ana\AppData\Local"),
        ]);
        assert_eq!(home_with(&w), Some(PathBuf::from(r"C:\Users\ana")));
        assert_eq!(
            config_with(true, &w),
            Some(PathBuf::from(r"C:\Users\ana\AppData\Roaming").join("farsub"))
        );
        assert_eq!(
            data_with(true, &w),
            Some(PathBuf::from(r"C:\Users\ana\AppData\Local").join("farsub"))
        );
        // Only the drive and path: still found.
        let d = vars(&[("HOMEDRIVE", "C:"), ("HOMEPATH", r"\Users\ana")]);
        assert_eq!(home_with(&d), Some(PathBuf::from(r"C:\Users\ana")));
        assert!(config_with(true, &d).is_some());
    }

    #[test]
    fn unix_folders_follow_xdg() {
        let u = vars(&[("HOME", "/home/ana")]);
        assert_eq!(
            config_with(false, &u),
            Some(PathBuf::from("/home/ana/.config/farsub"))
        );
        assert_eq!(
            data_with(false, &u),
            Some(PathBuf::from("/home/ana/.local/share/farsub"))
        );
        let x = vars(&[
            ("HOME", "/home/ana"),
            ("XDG_CONFIG_HOME", "/cfg"),
            ("FARSUB_DATA", "/d"),
        ]);
        assert_eq!(config_with(false, &x), Some(PathBuf::from("/cfg/farsub")));
        assert_eq!(data_with(false, &x), Some(PathBuf::from("/d")));
        assert_eq!(home_with(&vars(&[])), None);
    }
}
