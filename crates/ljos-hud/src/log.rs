//! Append-only HUD log (`LJOS_HUD_LOG`, else next to the summon socket).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Env override for the log path.
pub const LOG_ENV: &str = "LJOS_HUD_LOG";

/// Default and override path for the HUD log.
///
/// `LJOS_HUD_LOG` is read with `var_os`, so a path that is not text is
/// kept. Blank text is unset. Text is trimmed.
pub fn path() -> PathBuf {
    if let Some(path) = std::env::var_os(LOG_ENV).and_then(crate::summon::env_path) {
        return path;
    }
    let sock = crate::summon::default_socket_path();
    sock.parent()
        .unwrap_or_else(|| Path::new("/tmp"))
        .join("hud.log")
}

/// Append one line.
pub fn info(msg: &str) {
    let msg = msg.trim();
    if msg.is_empty() {
        return;
    }
    let path = path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "opens a path that is not a git hook"
    )]
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{msg}");
    };
}

/// Append an error line.
pub fn error(msg: &str) {
    info(&format!("error {msg}"));
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt as _;

    #[cfg(unix)]
    #[test]
    fn a_non_unicode_log_path_is_kept() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        let mut bytes = b"/run/hud-".to_vec();
        bytes.push(0xff);
        bytes.extend_from_slice(b".log");
        let raw = OsString::from_vec(bytes);
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(super::LOG_ENV, &raw);
        }
        let kept = super::path();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(super::LOG_ENV);
        }
        assert_eq!(kept, std::path::PathBuf::from(&raw));
    }
}
