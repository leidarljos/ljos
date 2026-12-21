//! Process flags for `ljos-hud`. The `ljos hud` launcher lives in ljos-cli.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::Parser;

use crate::app::{DEFAULT_WATCH_SECS, HUD_H, HUD_W};
use crate::detach;
use crate::summon::{self, SummonAction, SummonCli};

/// Smallest window edge `ljos-hud` will open.
pub const MIN_EDGE: u32 = 320;
/// Largest window edge `ljos-hud` will open.
pub const MAX_EDGE: u32 = 8192;
/// Shortest watch period, in whole seconds.
pub const MIN_WATCH_SECS: u64 = 1;
/// Longest watch period, in whole seconds.
pub const MAX_WATCH_SECS: u64 = 3600;

const SIZE_ENV: &str = "LJOS_HUD_SIZE";
const WATCH_ENV: &str = "LJOS_HUD_WATCH_SECS";

const SIZE_EXPECT: &str = "expected WxH such as 1100x720, with width and height from 320 to 8192";
const WATCH_EXPECT: &str = "expected a whole number of seconds from 1 to 3600";

/// Width, height and watch period after flags and variables are read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudNumbers {
    /// Window width.
    pub width: f32,
    /// Window height.
    pub height: f32,
    /// Seconds between watch polls.
    pub watch_secs: u64,
}

/// Read-only pane over due, claims, and trust.
#[derive(Debug, Clone, Default, Parser)]
#[command(name = "ljos-hud", version, about = "Read-only ljos seat pane")]
pub struct HudCli {
    /// Control socket path. Falls back to LJOS_HUD_SOCKET, then
    /// $XDG_RUNTIME_DIR/ljos/hud.sock.
    #[arg(short = 's', long)]
    pub socket: Option<PathBuf>,
    /// Stay on the terminal. Default detaches.
    #[arg(long)]
    pub foreground: bool,
    /// Show or hide a running HUD (compositor bind target).
    #[arg(long, group = "summon")]
    pub toggle: bool,
    /// Show a running HUD.
    #[arg(long, group = "summon")]
    pub show: bool,
    /// Hide a running HUD.
    #[arg(long, group = "summon")]
    pub hide: bool,
    /// Write a user-local .desktop launcher and Sway overlay include.
    #[arg(long)]
    pub install_desktop: bool,
    /// Window size as width x height. Falls back to LJOS_HUD_SIZE, then
    /// 1100x720. Each side is from 320 to 8192.
    // `allow_hyphen_values` keeps a leading dash as the `--size` value.
    #[arg(long, value_name = "WxH", allow_hyphen_values = true)]
    pub size: Option<String>,
    /// Watch period in whole seconds. Falls back to LJOS_HUD_WATCH_SECS,
    /// then 2. The number is from 1 to 3600.
    // `allow_hyphen_values` keeps a leading dash as the `--watch-secs` value.
    #[arg(long, value_name = "N", allow_hyphen_values = true)]
    pub watch_secs: Option<String>,
}

impl HudCli {
    /// Summon verb from flags, if any.
    pub fn summon_action(&self) -> Option<SummonAction> {
        if self.toggle {
            Some(SummonAction::Toggle)
        } else if self.show {
            Some(SummonAction::Show)
        } else if self.hide {
            Some(SummonAction::Hide)
        } else {
            None
        }
    }

    /// Whether the overlay starts mapped. `--hide` starts hidden.
    pub fn initial_visible(&self) -> bool {
        !self.hide || self.show || self.toggle
    }
}

/// Parse a window size of width, a lowercase x, and height.
///
/// Each side is a whole number from 320 to 8192.
/// Anything else is refused. The numbers are not clamped.
pub fn parse_size(raw: &str) -> Result<(u32, u32), &'static str> {
    let Some((width, height)) = raw.split_once('x') else {
        return Err(SIZE_EXPECT);
    };
    if height.contains('x') {
        return Err(SIZE_EXPECT);
    }
    let width = parse_edge(width)?;
    let height = parse_edge(height)?;
    if !(MIN_EDGE..=MAX_EDGE).contains(&width) || !(MIN_EDGE..=MAX_EDGE).contains(&height) {
        return Err(SIZE_EXPECT);
    }
    Ok((width, height))
}

fn parse_edge(raw: &str) -> Result<u32, &'static str> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(SIZE_EXPECT);
    }
    raw.parse().map_err(|_| SIZE_EXPECT)
}

/// Parse a watch period as a whole number of seconds from 1 to 3600.
///
/// A fraction, a sign, or a number outside that range is refused.
pub fn parse_watch_secs(raw: &str) -> Result<u64, &'static str> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WATCH_EXPECT);
    }
    let secs: u64 = raw.parse().map_err(|_| WATCH_EXPECT)?;
    if !(MIN_WATCH_SECS..=MAX_WATCH_SECS).contains(&secs) {
        return Err(WATCH_EXPECT);
    }
    Ok(secs)
}

/// A flag wins over the variable, and the variable wins over the default.
///
/// `env` is the only environment this reads.
pub fn size_from(flag: Option<&str>, env: &BTreeMap<String, String>) -> Result<(u32, u32), String> {
    if let Some(raw) = flag {
        return parse_size(raw).map_err(|form| format!("--size: {form}"));
    }
    if let Some(raw) = env.get(SIZE_ENV) {
        return parse_size(raw).map_err(|form| format!("{SIZE_ENV}: {form}"));
    }
    Ok((HUD_W as u32, HUD_H as u32))
}

/// A flag wins over the variable, and the variable wins over the default.
///
/// `env` is the only environment this reads.
pub fn watch_from(flag: Option<&str>, env: &BTreeMap<String, String>) -> Result<u64, String> {
    if let Some(raw) = flag {
        return parse_watch_secs(raw).map_err(|form| format!("--watch-secs: {form}"));
    }
    if let Some(raw) = env.get(WATCH_ENV) {
        return parse_watch_secs(raw).map_err(|form| format!("{WATCH_ENV}: {form}"));
    }
    Ok(DEFAULT_WATCH_SECS)
}

/// Resolve both options. The size is checked first, then the watch period.
pub fn hud_numbers(
    size_flag: Option<&str>,
    watch_flag: Option<&str>,
    env: &BTreeMap<String, String>,
) -> Result<HudNumbers, String> {
    let (width, height) = size_from(size_flag, env)?;
    let watch_secs = watch_from(watch_flag, env)?;
    Ok(HudNumbers {
        width: width as f32,
        height: height as f32,
        watch_secs,
    })
}

/// One `LJOS_HUD_SIZE` or `LJOS_HUD_WATCH_SECS` value.
///
/// `raw` is that variable's `OsStr`, or `None` when it is unset.
/// A blank or whitespace-only value is left out, the same as unset.
/// Any other text is kept as it was set, including surrounding spaces.
/// A value that is not text returns one error line naming the variable,
/// unless `flag` is set.
/// A set flag suppresses that error.
fn hud_text(
    name: &str,
    raw: Option<&std::ffi::OsStr>,
    flag: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    match raw.to_str() {
        Some(value) if value.trim().is_empty() => Ok(None),
        Some(value) => Ok(Some(value.to_string())),
        None if flag.is_none() => Err(format!("{name}: value is not text")),
        None => Ok(None),
    }
}

/// `LJOS_HUD_SIZE` and `LJOS_HUD_WATCH_SECS` from the environment.
///
/// See [`hud_text`]. A set size or watch flag wins over that variable.
fn hud_env(
    size_flag: Option<&str>,
    watch_flag: Option<&str>,
) -> Result<BTreeMap<String, String>, String> {
    let mut env = BTreeMap::new();
    for (name, flag) in [(SIZE_ENV, size_flag), (WATCH_ENV, watch_flag)] {
        let raw = std::env::var_os(name);
        if let Some(value) = hud_text(name, raw.as_deref(), flag)? {
            env.insert(name.to_string(), value);
        }
    }
    Ok(env)
}

/// Parse args and run: summon bounce, detach, or the iced loop.
pub fn run_cli() -> anyhow::Result<i32> {
    let cli = HudCli::parse();
    run_with(cli)
}

/// Run already-parsed flags: bounce off a live HUD, detach, or own the loop.
///
/// A bad window size or watch period prints one line and returns 2 before
/// a window or a socket is made.
pub fn run_with(cli: HudCli) -> anyhow::Result<i32> {
    let numbers = match hud_env(cli.size.as_deref(), cli.watch_secs.as_deref())
        .and_then(|env| hud_numbers(cli.size.as_deref(), cli.watch_secs.as_deref(), &env))
    {
        Ok(numbers) => numbers,
        Err(line) => {
            ljos_cli::say!("{line}");
            return Ok(2);
        }
    };
    if cli.install_desktop {
        crate::install_desktop::run_cli()?;
        return Ok(0);
    }
    if let Some(path) = cli.socket.as_ref() {
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(summon::SOCKET_ENV, path);
        }
    }
    if let Some(action) = cli.summon_action() {
        match summon::plan_summon_cli(action, summon::send_command(action)) {
            Ok(SummonCli::Done) => return Ok(0),
            Ok(SummonCli::StartShown) => {}
            Err(err) => return Err(err.into()),
        }
    }
    if !cli.foreground {
        return detach::start_detached(&cli);
    }
    run_owner(cli, numbers)
}

pub(crate) fn run_owner(cli: HudCli, numbers: HudNumbers) -> anyhow::Result<i32> {
    let _summon = match summon::install() {
        Ok(server) => Some(server),
        Err(summon::SummonError::AlreadyRunning(_)) => {
            if let Some(action) = cli.summon_action() {
                let _ = summon::send_command(action);
            }
            return Ok(0);
        }
        Err(summon::SummonError::Unsupported) => None,
        Err(err) => {
            crate::log::error(&format!("summon install: {err}"));
            return Err(err.into());
        }
    };
    crate::app::run(crate::app::BootOpts {
        visible: cli.initial_visible(),
        summon: _summon,
        width: numbers.width,
        height: numbers.height,
        watch_secs: numbers.watch_secs,
    })?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    #[cfg(unix)]
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt as _;

    fn env_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

    fn clear_hud_overrides() {
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(SIZE_ENV);
            std::env::remove_var(WATCH_ENV);
        }
    }

    #[test]
    fn parse_size_accepts_the_default_and_the_edges() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        assert_eq!(parse_size("1100x720").unwrap(), (1100, 720));
        assert_eq!(parse_size("900x600").unwrap(), (900, 600));
        assert_eq!(parse_size("320x320").unwrap(), (320, 320));
        assert_eq!(parse_size("8192x8192").unwrap(), (8192, 8192));
    }

    #[test]
    fn parse_size_refuses_uppercase_spaces_and_out_of_range() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        for raw in [
            "900X600",
            "0x0",
            "100x100",
            "9000x9000",
            "abc",
            "1100",
            "1100x",
            "x720",
            "1100 x 720",
            " 1100x720",
            "1100x720 ",
            "319x320",
            "320x8193",
            "1100x720x1",
        ] {
            let err = parse_size(raw).expect_err(raw);
            assert!(err.contains("1100x720"), "{raw}: {err}");
            assert!(err.contains("320"), "{raw}: {err}");
            assert!(err.contains("8192"), "{raw}: {err}");
        }
    }

    #[test]
    fn parse_watch_secs_accepts_the_ends_of_the_range() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        assert_eq!(parse_watch_secs("1").unwrap(), 1);
        assert_eq!(parse_watch_secs("2").unwrap(), 2);
        assert_eq!(parse_watch_secs("3600").unwrap(), 3600);
    }

    #[test]
    fn parse_watch_secs_refuses_a_bad_period() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        for raw in ["0", "3601", "-1", "1.5", "abc", "", " 1", "1 ", "+1"] {
            let err = parse_watch_secs(raw).expect_err(raw);
            assert!(err.contains('1'), "{raw}: {err}");
            assert!(err.contains("3600"), "{raw}: {err}");
        }
    }

    #[test]
    fn size_flag_wins_over_the_variable_and_the_default() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_SIZE", "800x500")]);
        assert_eq!(size_from(Some("900x600"), &env).unwrap(), (900, 600));
        assert_eq!(size_from(None, &env).unwrap(), (800, 500));
        assert_eq!(size_from(None, &BTreeMap::new()).unwrap(), (1100, 720));
    }

    #[test]
    fn a_good_size_flag_ignores_a_bad_variable() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_SIZE", "nope")]);
        assert_eq!(size_from(Some("900x600"), &env).unwrap(), (900, 600));
    }

    #[test]
    fn a_bad_size_names_the_flag_or_the_variable() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_SIZE", "100x100")]);
        let flag = size_from(Some("bad"), &env).unwrap_err();
        assert!(flag.starts_with("--size: "), "{flag}");
        assert!(flag.contains("320") && flag.contains("8192"), "{flag}");
        let variable = size_from(None, &env).unwrap_err();
        assert!(variable.starts_with("LJOS_HUD_SIZE: "), "{variable}");
        assert!(variable.contains("1100x720"), "{variable}");
    }

    #[test]
    fn watch_flag_wins_over_the_variable_and_the_default() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_WATCH_SECS", "9")]);
        assert_eq!(watch_from(Some("4"), &env).unwrap(), 4);
        assert_eq!(watch_from(None, &env).unwrap(), 9);
        assert_eq!(watch_from(None, &BTreeMap::new()).unwrap(), 2);
    }

    #[test]
    fn a_good_watch_flag_ignores_a_bad_variable() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_WATCH_SECS", "0")]);
        assert_eq!(watch_from(Some("4"), &env).unwrap(), 4);
    }

    #[test]
    fn a_bad_watch_period_names_the_flag_or_the_variable() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_WATCH_SECS", "1.5")]);
        let flag = watch_from(Some("-1"), &env).unwrap_err();
        assert!(flag.starts_with("--watch-secs: "), "{flag}");
        assert!(flag.contains("3600"), "{flag}");
        let variable = watch_from(None, &env).unwrap_err();
        assert!(variable.starts_with("LJOS_HUD_WATCH_SECS: "), "{variable}");
    }

    #[test]
    fn numbers_use_each_options_own_precedence() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let env = env_of(&[("LJOS_HUD_SIZE", "800x500"), ("LJOS_HUD_WATCH_SECS", "9")]);
        let numbers = hud_numbers(Some("900x600"), None, &env).unwrap();
        assert_eq!(numbers.width, 900.0);
        assert_eq!(numbers.height, 600.0);
        assert_eq!(numbers.watch_secs, 9);
        let defaults = hud_numbers(None, None, &BTreeMap::new()).unwrap();
        assert_eq!(defaults.width, HUD_W);
        assert_eq!(defaults.height, HUD_H);
        assert_eq!(defaults.watch_secs, DEFAULT_WATCH_SECS);
    }

    #[test]
    fn parse_foreground_and_summon_flags() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let cli = HudCli::parse_from(["ljos-hud", "--foreground", "--toggle"]);
        assert!(cli.foreground);
        assert_eq!(cli.summon_action(), Some(SummonAction::Toggle));
        assert!(cli.initial_visible());
    }

    #[test]
    fn toggle_accepts_size_and_watch_flags() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let cli = HudCli::parse_from([
            "ljos-hud",
            "--toggle",
            "--size",
            "900x600",
            "--watch-secs",
            "4",
        ]);
        assert_eq!(cli.summon_action(), Some(SummonAction::Toggle));
        let numbers = hud_numbers(
            cli.size.as_deref(),
            cli.watch_secs.as_deref(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(numbers.width, 900.0);
        assert_eq!(numbers.height, 600.0);
        assert_eq!(numbers.watch_secs, 4);
    }

    #[test]
    fn hide_starts_hidden() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let cli = HudCli::parse_from(["ljos-hud", "--hide", "--foreground"]);
        assert!(!cli.initial_visible());
        assert_eq!(cli.summon_action(), Some(SummonAction::Hide));
    }

    #[test]
    fn help_is_in_the_cli() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let help = HudCli::command().render_help().to_string();
        assert!(help.contains("--foreground"));
        assert!(help.contains("--toggle"));
        assert!(help.contains("--install-desktop"));
        assert!(help.contains("--hide"));
        assert!(help.contains("--size"));
        assert!(help.contains("--watch-secs"));
    }

    #[test]
    fn a_blank_variable_reads_as_unset() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        clear_hud_overrides();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(SIZE_ENV, " \t");
            std::env::set_var(WATCH_ENV, "");
        }
        let numbers = hud_numbers(None, None, &hud_env(None, None).unwrap()).unwrap();
        assert_eq!(numbers.width, HUD_W);
        assert_eq!(numbers.height, HUD_H);
        assert_eq!(numbers.watch_secs, DEFAULT_WATCH_SECS);
        let flagged =
            hud_numbers(Some("900x600"), Some("4"), &hud_env(None, None).unwrap()).unwrap();
        assert_eq!(flagged.width, 900.0);
        assert_eq!(flagged.watch_secs, 4);
        let blank_size = hud_numbers(Some(""), None, &BTreeMap::new()).unwrap_err();
        assert!(blank_size.starts_with("--size: "), "{blank_size}");
        let blank_watch = hud_numbers(None, Some("   "), &BTreeMap::new()).unwrap_err();
        assert!(blank_watch.starts_with("--watch-secs: "), "{blank_watch}");
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(SIZE_ENV, "nope");
        }
        let bad = hud_numbers(None, None, &hud_env(None, None).unwrap()).unwrap_err();
        assert!(bad.starts_with("LJOS_HUD_SIZE: "), "{bad}");
    }

    #[test]
    fn a_dash_value_is_the_flag_value() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let watch = HudCli::try_parse_from(["ljos-hud", "--watch-secs", "-1"]).unwrap();
        assert_eq!(watch.watch_secs.as_deref(), Some("-1"));
        let joined = HudCli::try_parse_from(["ljos-hud", "--watch-secs=-1"]).unwrap();
        assert_eq!(joined.watch_secs.as_deref(), Some("-1"));
        let size = HudCli::try_parse_from(["ljos-hud", "--size", "-1x720"]).unwrap();
        assert_eq!(size.size.as_deref(), Some("-1x720"));
        let wide = HudCli::try_parse_from(["ljos-hud", "--size=-5x720"]).unwrap();
        assert_eq!(wide.size.as_deref(), Some("-5x720"));
    }

    #[test]
    fn a_bad_size_returns_2() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        clear_hud_overrides();
        let code = run_with(HudCli {
            foreground: true,
            size: Some("bad".to_string()),
            ..HudCli::default()
        })
        .unwrap();
        assert_eq!(code, 2);
    }

    #[test]
    fn hide_accepts_a_size_and_a_watch_period() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        clear_hud_overrides();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("none.sock");
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(summon::SOCKET_ENV, &path);
        }
        let code = run_with(HudCli {
            foreground: true,
            hide: true,
            size: Some("900x600".to_string()),
            watch_secs: Some("3".to_string()),
            ..HudCli::default()
        })
        .unwrap();
        assert_eq!(code, 0);
        assert!(!path.exists());
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(summon::SOCKET_ENV);
        }
    }

    #[cfg(unix)]
    #[test]
    fn hide_without_socket_is_zero() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        clear_hud_overrides();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("none.sock");
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(summon::SOCKET_ENV, &path);
        }
        let code = run_with(HudCli {
            foreground: true,
            hide: true,
            ..HudCli::default()
        })
        .unwrap();
        assert_eq!(code, 0);
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(summon::SOCKET_ENV);
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_env_names_the_variable_and_exits_2() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        clear_hud_overrides();
        let raw = OsString::from_vec(vec![0xff]);
        for name in [SIZE_ENV, WATCH_ENV] {
            clear_hud_overrides();
            #[allow(unused_unsafe)]
            unsafe {
                std::env::set_var(name, &raw);
            }
            let err = hud_env(None, None).unwrap_err();
            assert!(err.starts_with(&format!("{name}: ")), "{err}");
            assert!(err.contains("is not text"), "{err}");
            let code = run_with(HudCli {
                foreground: true,
                ..HudCli::default()
            })
            .unwrap();
            assert_eq!(code, 2);
        }
        clear_hud_overrides();
    }

    #[cfg(unix)]
    #[test]
    fn a_flag_beats_a_non_unicode_variable() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let raw = OsString::from_vec(vec![0xff]);
        let err = hud_text(SIZE_ENV, Some(raw.as_os_str()), None).unwrap_err();
        assert!(err.starts_with("LJOS_HUD_SIZE: "), "{err}");
        assert!(err.contains("is not text"), "{err}");
        assert!(hud_text(SIZE_ENV, Some(raw.as_os_str()), Some("900x600"))
            .unwrap()
            .is_none());
        let numbers = hud_numbers(Some("900x600"), None, &BTreeMap::new()).unwrap();
        assert_eq!(numbers.width, 900.0);
        assert_eq!(numbers.height, 600.0);
        let watch = OsString::from_vec(vec![0xfe]);
        let err = hud_text(WATCH_ENV, Some(watch.as_os_str()), None).unwrap_err();
        assert!(err.starts_with("LJOS_HUD_WATCH_SECS: "), "{err}");
        assert!(hud_text(WATCH_ENV, Some(watch.as_os_str()), Some("4"))
            .unwrap()
            .is_none());

        let _guard = crate::env_lock();
        clear_hud_overrides();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("none.sock");
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(SIZE_ENV, &raw);
            std::env::set_var(WATCH_ENV, &watch);
            std::env::set_var(summon::SOCKET_ENV, &path);
        }
        let code = run_with(HudCli {
            foreground: true,
            hide: true,
            size: Some("900x600".to_string()),
            watch_secs: Some("4".to_string()),
            ..HudCli::default()
        })
        .unwrap();
        assert_eq!(code, 0);
        clear_hud_overrides();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(summon::SOCKET_ENV);
        }
    }
}
