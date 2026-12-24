//! Weaker detach: `process_group(0)` only. No `setsid`, no `pre_exec`.

use std::fs::OpenOptions;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cli::HudCli;
use crate::summon;

/// Child argv for a detached owner: always `--foreground`, never a summon verb
/// that would bounce off a live socket.
pub fn child_args(cli: &HudCli) -> Vec<String> {
    let mut args = vec!["--foreground".to_string()];
    if let Some(socket) = &cli.socket {
        args.push("--socket".into());
        args.push(socket.display().to_string());
    }
    if let Some(size) = &cli.size {
        args.push("--size".into());
        args.push(size.clone());
    }
    if let Some(watch) = &cli.watch_secs {
        args.push("--watch-secs".into());
        args.push(watch.clone());
    }
    if cli.hide && !cli.show && !cli.toggle {
        args.push("--hide".into());
    }
    args
}

/// Spawn this executable with [`child_args`] and wait until the summon socket
/// accepts.
pub fn start_detached(cli: &HudCli) -> anyhow::Result<i32> {
    if summon::already_running() {
        return Ok(0);
    }
    let log_path = crate::log::path();
    if let Some(parent) = log_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "opens a path that is not a git hook"
    )]
    let mut log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    let _ = writeln!(
        log_file,
        "\n--- ljos-hud --foreground spawn parent={} ---",
        std::process::id()
    );
    let exe = std::env::current_exe()?;
    let stdout = log_file.try_clone()?;
    let token = summon::peek_env_token();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(&exe);
    cmd.args(child_args(cli))
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(log_file));
    // The child keeps this process's directory unless that directory is
    // the parked one. A relative `TMPDIR` or `VISSUE_ROOT` is resolved
    // before the move, in the same place `ljos hud` uses.
    if let Some(dir) = ljos_cli::parked_replacement_dir() {
        cmd.current_dir(dir);
    }
    if let Some(tok) = &token {
        cmd.env("XDG_ACTIVATION_TOKEN", tok);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let _child = cmd.spawn()?;
    let _ = summon::take_env_token_with_log(false);
    wait_until_accepts(&summon::default_socket_path(), Duration::from_secs(8));
    Ok(0)
}

fn wait_until_accepts(path: &std::path::Path, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if summon::socket_accepts(path) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> HudCli {
        HudCli::default()
    }

    #[test]
    fn child_always_foreground_and_drops_toggle() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let mut cli = base();
        cli.toggle = true;
        let args = child_args(&cli);
        assert!(args.contains(&"--foreground".into()));
        assert!(!args.iter().any(|a| a == "--toggle"));
        assert!(
            !args.iter().any(|a| a.contains("XDG") || a.contains("tok")),
            "token is forwarded in env, not argv"
        );
    }

    #[test]
    fn child_keeps_size_and_watch() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let mut cli = base();
        cli.size = Some("900x600".to_string());
        cli.watch_secs = Some("4".to_string());
        let args = child_args(&cli);
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--size" && pair[1] == "900x600"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--watch-secs" && pair[1] == "4"));
    }

    #[test]
    fn child_keeps_hide() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let mut cli = base();
        cli.hide = true;
        let args = child_args(&cli);
        assert!(args.contains(&"--hide".into()));
    }

    #[cfg(unix)]
    #[test]
    fn start_detached_is_noop_when_summon_accepts() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        use std::os::unix::net::UnixListener;

        let _guard = crate::env_lock();
        let room = if cfg!(target_os = "macos") { 103 } else { 107 };
        let dir = if std::env::temp_dir().as_os_str().len() + 24 < room {
            tempfile::tempdir().unwrap()
        } else {
            tempfile::tempdir_in("/tmp").unwrap()
        };
        let path = dir.path().join("hud.sock");
        let _listener = UnixListener::bind(&path).unwrap();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(crate::summon::SOCKET_ENV, path.to_str().unwrap());
        }
        let code = start_detached(&base()).unwrap();
        assert_eq!(code, 0);
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(crate::summon::SOCKET_ENV);
        }
        drop(_listener);
    }
}
