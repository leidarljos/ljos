//! Unix summon socket for compositor binds (`ljos hud --toggle`).
//!
//! Commands are one line: `show`, `hide`, `toggle`, plus an optional
//! xdg-activation token. `--hide` with no listener exits 0.

#[cfg(unix)]
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

/// Env override for the summon socket path.
pub const SOCKET_ENV: &str = "LJOS_HUD_SOCKET";

/// Operator action for the iced loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummonAction {
    /// Map the HUD window.
    Show,
    /// Unmap the HUD window.
    Hide,
    /// Invert mapped state.
    Toggle,
}

/// One summon request: verb plus optional xdg-activation token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummonRequest {
    /// Verb the iced loop applies.
    pub action: SummonAction,
    /// Optional xdg-activation token; never set on [`SummonAction::Hide`].
    pub token: Option<String>,
}

impl SummonRequest {
    /// Request `action` with no activation token.
    pub fn new(action: SummonAction) -> Self {
        Self {
            action,
            token: None,
        }
    }
}

/// Why a summon send or bind failed.
#[derive(Debug)]
pub enum SummonError {
    /// Summon sockets are Unix-only.
    Unsupported,
    /// Socket path resolved empty.
    NoPath,
    /// No HUD is accepting on this path.
    NotRunning(String),
    /// Another HUD already owns this path.
    AlreadyRunning(String),
    /// Filesystem or stream I/O failed.
    Io(std::io::Error),
    /// Thread spawn or other bind-side failure.
    Other(String),
}

impl std::fmt::Display for SummonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => write!(f, "summon socket not available on this platform"),
            Self::NoPath => write!(f, "summon socket path could not be resolved"),
            Self::NotRunning(path) => write!(f, "HUD summon socket not accepting ({path})"),
            Self::AlreadyRunning(path) => write!(f, "HUD summon socket already in use ({path})"),
            Self::Io(err) => write!(f, "{err}"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for SummonError {}

impl From<std::io::Error> for SummonError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Holds the listener thread and bound path for process lifetime.
#[derive(Debug)]
pub struct SummonServer {
    path: PathBuf,
    #[allow(dead_code)]
    join: Option<thread::JoinHandle<()>>,
}

impl Drop for SummonServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Parse a single command line (trimmed, case-insensitive).
pub fn parse_command(raw: &str) -> Option<SummonAction> {
    parse_request(raw).map(|r| r.action)
}

/// Parse `show` / `hide` / `toggle` and an optional same-line token.
pub fn parse_request(raw: &str) -> Option<SummonRequest> {
    let line = raw.trim();
    if line.is_empty() {
        return None;
    }
    let mut parts = line.splitn(2, char::is_whitespace);
    let verb = parts.next()?.to_ascii_lowercase();
    let action = match verb.as_str() {
        "show" => SummonAction::Show,
        "hide" => SummonAction::Hide,
        "toggle" => SummonAction::Toggle,
        _ => return None,
    };
    let token = parts
        .next()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .and_then(sanitize_token);
    let token = match action {
        SummonAction::Hide => None,
        _ => token,
    };
    Some(SummonRequest { action, token })
}

/// Token after trim: 1..=512 bytes, no CR/LF.
pub fn sanitize_token(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t.len() > 512 || t.contains('\n') || t.contains('\r') {
        return None;
    }
    Some(t.to_string())
}

fn read_env_token() -> Option<String> {
    match std::env::var("XDG_ACTIVATION_TOKEN") {
        Ok(raw) => Some(raw),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            crate::log::error("XDG_ACTIVATION_TOKEN: value is not text");
            None
        }
    }
}

/// Read `XDG_ACTIVATION_TOKEN` without unsetting a text value.
///
/// A value that is not text writes one log line naming the variable and
/// is removed. A later peek, a take, or a detached child then does not
/// see that value and does not write the line again.
pub fn peek_env_token() -> Option<String> {
    let token = read_env_token();
    if token.is_none() && std::env::var_os("XDG_ACTIVATION_TOKEN").is_some() {
        // The read returns None both when the variable is absent and when
        // its value is not text. Only a non-text value is still set here.
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var("XDG_ACTIVATION_TOKEN");
        }
    }
    token.as_deref().and_then(sanitize_token)
}

/// Read `XDG_ACTIVATION_TOKEN` and unset it and `DESKTOP_STARTUP_ID`.
///
/// A value that is not text writes one log line naming the variable.
pub fn take_env_token() -> Option<String> {
    let raw = read_env_token();
    #[allow(unused_unsafe)]
    unsafe {
        std::env::remove_var("XDG_ACTIVATION_TOKEN");
        std::env::remove_var("DESKTOP_STARTUP_ID");
    }
    raw.as_deref().and_then(sanitize_token)
}

/// Wire form for `action` (one word, no newline).
pub fn command_word(action: SummonAction) -> &'static str {
    match action {
        SummonAction::Show => "show",
        SummonAction::Hide => "hide",
        SummonAction::Toggle => "toggle",
    }
}

/// Blank text is unset. Text is trimmed. Bytes that are not text are kept
/// as they are.
pub(crate) fn env_path(raw: std::ffi::OsString) -> Option<PathBuf> {
    match raw.to_str() {
        Some(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(PathBuf::from(t))
            }
        }
        None => Some(PathBuf::from(raw)),
    }
}

/// Default path: `$XDG_RUNTIME_DIR/ljos/hud.sock`, or the env override.
pub fn default_socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os(SOCKET_ENV).and_then(env_path) {
        return path;
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").and_then(env_path) {
        return runtime.join("ljos").join("hud.sock");
    }
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".ljos/run/hud.sock"))
        .unwrap_or_else(|| PathBuf::from("/tmp/ljos-hud.sock"))
}

/// True when a HUD already owns the default summon socket.
pub fn already_running() -> bool {
    socket_accepts(&default_socket_path())
}

/// True when a listener is bound (connect succeeds).
pub fn socket_accepts(path: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::net::UnixStream::connect(path).is_ok()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// True when the socket is absent so a compositor bind cannot talk to a HUD.
pub fn is_summon_miss(err: &SummonError) -> bool {
    matches!(
        err,
        SummonError::NotRunning(_) | SummonError::NoPath | SummonError::Unsupported
    )
}

/// What `--show` / `--hide` / `--toggle` should do after talking to the socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummonCli {
    /// Command delivered, or hide with nothing running.
    Done,
    /// Start a new HUD and show the overlay.
    StartShown,
}

/// Plan the binary's next step after [`send_command`].
pub fn plan_summon_cli(
    action: SummonAction,
    result: Result<(), SummonError>,
) -> Result<SummonCli, SummonError> {
    match result {
        Ok(()) => Ok(SummonCli::Done),
        Err(err) if is_summon_miss(&err) && matches!(action, SummonAction::Hide) => {
            Ok(SummonCli::Done)
        }
        Err(err) if is_summon_miss(&err) => Ok(SummonCli::StartShown),
        Err(err) => Err(err),
    }
}

/// Send one summon command to a running HUD.
///
/// Hide always unsets the env token and does not activate. Show and toggle
/// peek the token for the wire. A text value is unset only after a successful
/// send, so a miss can still boot an owner that guest-activates. A peek removes
/// a value that is not text.
pub fn send_command(action: SummonAction) -> Result<(), SummonError> {
    match action {
        SummonAction::Hide => {
            let _ = take_env_token();
            send_request(SummonRequest::new(action))
        }
        _ => {
            let token = peek_env_token();
            let result = send_request(SummonRequest { action, token });
            if result.is_ok() {
                let _ = take_env_token();
            }
            result
        }
    }
}

/// Send a parsed request to the default socket.
pub fn send_request(req: SummonRequest) -> Result<(), SummonError> {
    #[cfg(unix)]
    {
        send_request_to(&default_socket_path(), &req)
    }
    #[cfg(not(unix))]
    {
        let _ = req;
        Err(SummonError::Unsupported)
    }
}

/// Send `action` to `path` (no env token).
pub fn send_command_to(path: &Path, action: SummonAction) -> Result<(), SummonError> {
    send_request_to(path, &SummonRequest::new(action))
}

/// Write one framed Cap'n Proto summon request to `path`.
pub fn send_request_to(path: &Path, req: &SummonRequest) -> Result<(), SummonError> {
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let mut stream = UnixStream::connect(path)
            .map_err(|err| SummonError::NotRunning(format!("{}: {err}", path.display())))?;
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let payload = encode_request_capnp(req)?;
        ljos_cli::wire::write_frame(&mut stream, &payload)?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (path, req);
        Err(SummonError::Unsupported)
    }
}

/// Encode `req` as a Cap'n Proto `HudSummonRequest` payload.
pub fn encode_request_capnp(req: &SummonRequest) -> Result<Vec<u8>, SummonError> {
    let kind = match req.action {
        SummonAction::Show => ljos_cli::wire::HudSummonKind::Show,
        SummonAction::Hide => ljos_cli::wire::HudSummonKind::Hide,
        SummonAction::Toggle => ljos_cli::wire::HudSummonKind::Toggle,
    };
    let tok = match req.action {
        SummonAction::Hide => None,
        _ => req.token.as_deref().and_then(sanitize_token),
    };
    ljos_cli::wire::encode_hud_summon(kind, tok.as_deref())
        .map_err(|err| SummonError::Other(format!("encode capnp summon: {err}")))
}

/// Decode a Cap'n Proto `HudSummonRequest` payload into a [`SummonRequest`].
pub fn decode_request_capnp(bytes: &[u8]) -> Option<SummonRequest> {
    let (kind, token) = ljos_cli::wire::decode_hud_summon(bytes).ok()?;
    let action = match kind {
        ljos_cli::wire::HudSummonKind::Show => SummonAction::Show,
        ljos_cli::wire::HudSummonKind::Hide => SummonAction::Hide,
        ljos_cli::wire::HudSummonKind::Toggle => SummonAction::Toggle,
    };
    let token = match action {
        SummonAction::Hide => None,
        _ => token.as_deref().and_then(sanitize_token),
    };
    Some(SummonRequest { action, token })
}

/// Canonical wire: `verb` or `verb token`, always one LF.
pub fn encode_request(req: &SummonRequest) -> String {
    match req.action {
        SummonAction::Hide => format!("{}\n", command_word(req.action)),
        _ => match req.token.as_deref().and_then(sanitize_token) {
            Some(tok) => format!("{} {tok}\n", command_word(req.action)),
            None => format!("{}\n", command_word(req.action)),
        },
    }
}

/// Bind the summon socket and start the accept thread.
pub fn install() -> Result<SummonServer, SummonError> {
    #[cfg(unix)]
    {
        install_unix()
    }
    #[cfg(not(unix))]
    {
        Err(SummonError::Unsupported)
    }
}

/// Non-blocking read of the next queued summon request.
pub fn try_recv() -> Option<SummonRequest> {
    let guard = action_pair().1.lock().ok()?;
    guard.try_recv().ok()
}

fn action_pair() -> &'static (SyncSender<SummonRequest>, Mutex<Receiver<SummonRequest>>) {
    static PAIR: OnceLock<(SyncSender<SummonRequest>, Mutex<Receiver<SummonRequest>>)> =
        OnceLock::new();
    PAIR.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(16);
        (tx, Mutex::new(rx))
    })
}

#[cfg(unix)]
fn action_sender() -> SyncSender<SummonRequest> {
    action_pair().0.clone()
}

#[cfg(unix)]
fn prepare_bind_path(path: &Path) -> Result<(), SummonError> {
    if socket_accepts(path) {
        return Err(SummonError::AlreadyRunning(path.display().to_string()));
    }
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[cfg(unix)]
fn install_unix() -> Result<SummonServer, SummonError> {
    use std::os::unix::net::UnixListener;

    let path = default_socket_path();
    if path.as_os_str().is_empty() {
        return Err(SummonError::NoPath);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            #[expect(
                clippy::disallowed_methods,
                reason = "sets the mode of a path that is not a git hook"
            )]
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    prepare_bind_path(&path)?;
    let listener = UnixListener::bind(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::AddrInUse {
            SummonError::AlreadyRunning(path.display().to_string())
        } else {
            SummonError::Io(err)
        }
    })?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        #[expect(
            clippy::disallowed_methods,
            reason = "sets the mode of a path that is not a git hook"
        )]
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    let _ = action_sender();
    let join = thread::Builder::new()
        .name("ljos-hud-summon".into())
        .spawn(move || accept_loop(listener))
        .map_err(|err| SummonError::Other(format!("spawn summon thread: {err}")))?;
    Ok(SummonServer {
        path,
        join: Some(join),
    })
}

#[cfg(unix)]
fn accept_loop(listener: std::os::unix::net::UnixListener) {
    let tx = action_sender();
    loop {
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if let Some(req) = read_action(stream) {
            if tx.send(req).is_err() {
                break;
            }
        }
    }
}

#[cfg(unix)]
fn read_action(stream: std::os::unix::net::UnixStream) -> Option<SummonRequest> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut reader = BufReader::new(stream);
    let mut first = [0u8; 1];
    reader.read_exact(&mut first).ok()?;
    if first[0] == ljos_cli::wire::FRAME_MAGIC[0] {
        let mut rest = [0u8; 3];
        reader.read_exact(&mut rest).ok()?;
        let magic = [first[0], rest[0], rest[1], rest[2]];
        if ljos_cli::wire::is_frame_magic(&magic) {
            let payload = ljos_cli::wire::read_frame_after_magic(&mut reader).ok()?;
            return decode_request_capnp(&payload);
        }
        let mut raw = magic.to_vec();
        let _ = reader.read_until(b'\n', &mut raw);
        let line = String::from_utf8_lossy(&raw);
        return parse_request(&line);
    }
    let mut raw = vec![first[0]];
    reader.read_until(b'\n', &mut raw).ok()?;
    let line = String::from_utf8_lossy(&raw);
    parse_request(&line)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt as _;

    #[test]
    fn parse_command_words() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        assert_eq!(parse_command("show"), Some(SummonAction::Show));
        assert_eq!(parse_command(" HIDE\n"), Some(SummonAction::Hide));
        assert_eq!(parse_command("Toggle"), Some(SummonAction::Toggle));
        assert_eq!(parse_command("quit"), None);
    }

    #[test]
    fn parse_request_keeps_token_on_show_and_toggle() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        assert_eq!(
            parse_request("toggle abc.def"),
            Some(SummonRequest {
                action: SummonAction::Toggle,
                token: Some("abc.def".into()),
            })
        );
        assert_eq!(
            parse_request("show  tok-1 "),
            Some(SummonRequest {
                action: SummonAction::Show,
                token: Some("tok-1".into()),
            })
        );
        assert_eq!(
            parse_request("hide leftover"),
            Some(SummonRequest::new(SummonAction::Hide))
        );
    }

    #[test]
    fn sanitize_token_rejects_empty_newline_and_oversize() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        assert_eq!(sanitize_token("  "), None);
        assert_eq!(sanitize_token("a\nb"), None);
        assert_eq!(sanitize_token("a\rb"), None);
        assert_eq!(sanitize_token(&"x".repeat(513)), None);
        assert_eq!(sanitize_token("ok"), Some("ok".into()));
    }

    #[test]
    fn hide_miss_is_done() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let err = SummonError::NotRunning("missing.sock".into());
        assert_eq!(
            plan_summon_cli(SummonAction::Hide, Err(err)).unwrap(),
            SummonCli::Done
        );
        assert_eq!(
            plan_summon_cli(SummonAction::Show, Err(SummonError::NoPath)).unwrap(),
            SummonCli::StartShown
        );
        assert_eq!(
            plan_summon_cli(SummonAction::Toggle, Err(SummonError::Unsupported)).unwrap(),
            SummonCli::StartShown
        );
        assert_eq!(
            plan_summon_cli(SummonAction::Show, Ok(())).unwrap(),
            SummonCli::Done
        );
        assert!(plan_summon_cli(SummonAction::Show, Err(SummonError::Other("x".into()))).is_err());
    }

    #[test]
    fn take_env_token_unsets_activation_vars() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var("XDG_ACTIVATION_TOKEN", "tok-xyz");
            std::env::set_var("DESKTOP_STARTUP_ID", "startup");
        }
        let tok = take_env_token();
        assert_eq!(tok.as_deref(), Some("tok-xyz"));
        assert!(std::env::var("XDG_ACTIVATION_TOKEN").is_err());
        assert!(std::env::var("DESKTOP_STARTUP_ID").is_err());
    }

    #[test]
    fn peek_env_token_leaves_activation_vars() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var("XDG_ACTIVATION_TOKEN", "tok-peek");
            std::env::set_var("DESKTOP_STARTUP_ID", "startup");
        }
        assert_eq!(peek_env_token().as_deref(), Some("tok-peek"));
        assert_eq!(
            std::env::var("XDG_ACTIVATION_TOKEN").ok().as_deref(),
            Some("tok-peek")
        );
        assert_eq!(
            std::env::var("DESKTOP_STARTUP_ID").ok().as_deref(),
            Some("startup")
        );
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var("XDG_ACTIVATION_TOKEN");
            std::env::remove_var("DESKTOP_STARTUP_ID");
        }
    }

    #[cfg(unix)]
    #[test]
    fn send_command_show_miss_keeps_token() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("miss-show.sock");
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(SOCKET_ENV, &path);
            std::env::set_var("XDG_ACTIVATION_TOKEN", "tok-keep");
            std::env::set_var("DESKTOP_STARTUP_ID", "startup");
        }
        let err = send_command(SummonAction::Show).unwrap_err();
        assert!(is_summon_miss(&err));
        assert_eq!(
            std::env::var("XDG_ACTIVATION_TOKEN").ok().as_deref(),
            Some("tok-keep")
        );
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(SOCKET_ENV);
            std::env::remove_var("XDG_ACTIVATION_TOKEN");
            std::env::remove_var("DESKTOP_STARTUP_ID");
        }
    }

    #[cfg(unix)]
    #[test]
    fn send_command_hide_miss_unsets_token() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("miss-hide.sock");
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(SOCKET_ENV, &path);
            std::env::set_var("XDG_ACTIVATION_TOKEN", "tok-hide");
            std::env::set_var("DESKTOP_STARTUP_ID", "startup");
        }
        let err = send_command(SummonAction::Hide).unwrap_err();
        assert!(is_summon_miss(&err));
        assert!(std::env::var("XDG_ACTIVATION_TOKEN").is_err());
        assert!(std::env::var("DESKTOP_STARTUP_ID").is_err());
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(SOCKET_ENV);
        }
    }

    #[test]
    fn encode_request_one_line() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        assert_eq!(
            encode_request(&SummonRequest::new(SummonAction::Toggle)),
            "toggle\n"
        );
        assert_eq!(
            encode_request(&SummonRequest {
                action: SummonAction::Show,
                token: Some("t1".into()),
            }),
            "show t1\n"
        );
        assert_eq!(
            encode_request(&SummonRequest {
                action: SummonAction::Hide,
                token: Some("ignored".into()),
            }),
            "hide\n"
        );
    }

    #[test]
    fn default_path_ends_with_hud_sock() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(SOCKET_ENV);
        }
        let path = default_socket_path();
        assert_eq!(path.file_name().unwrap(), "hud.sock");
    }

    #[test]
    fn without_a_runtime_dir_the_socket_is_under_home_and_not_the_temp_dir() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(SOCKET_ENV);
            std::env::remove_var("XDG_RUNTIME_DIR");
            std::env::set_var("HOME", "/home/ada");
        }
        assert_eq!(
            default_socket_path(),
            Path::new("/home/ada/.ljos/run/hud.sock")
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_action_accepts_capnp_frames_and_legacy_text() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        use std::io::Write as _;
        use std::os::unix::net::UnixStream;

        let req = SummonRequest {
            action: SummonAction::Show,
            token: Some("tok-capnp".into()),
        };
        let (mut writer, reader) = UnixStream::pair().unwrap();
        let payload = encode_request_capnp(&req).unwrap();
        ljos_cli::wire::write_frame(&mut writer, &payload).unwrap();
        drop(writer);
        assert_eq!(read_action(reader), Some(req));

        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(b"toggle tok-legacy\n").unwrap();
        drop(writer);
        assert_eq!(
            read_action(reader),
            Some(SummonRequest {
                action: SummonAction::Toggle,
                token: Some("tok-legacy".into()),
            })
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_socket_and_runtime_dir_paths_are_kept() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let mut sock_bytes = b"/run/ljos-".to_vec();
        sock_bytes.push(0xff);
        sock_bytes.extend_from_slice(b".sock");
        let sock = OsString::from_vec(sock_bytes);
        assert_eq!(env_path(sock.clone()), Some(PathBuf::from(&sock)));

        let _guard = crate::env_lock();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var(SOCKET_ENV, &sock);
        }
        assert_eq!(default_socket_path(), PathBuf::from(&sock));

        let mut runtime_bytes = b"/run/user-".to_vec();
        runtime_bytes.push(0xff);
        let runtime = OsString::from_vec(runtime_bytes);
        assert_eq!(env_path(runtime.clone()), Some(PathBuf::from(&runtime)));
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(SOCKET_ENV);
            std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        }
        assert_eq!(
            default_socket_path(),
            PathBuf::from(&runtime).join("ljos").join("hud.sock")
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_activation_token_logs_the_variable() {
        let _process_read = ljos_test_boot::env_read_lock();
        let _process = ljos_test_boot::env_lock();
        let _guard = crate::env_lock();
        let raw = OsString::from_vec(vec![0xff]);
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var(crate::log::LOG_ENV);
            std::env::remove_var(SOCKET_ENV);
            std::env::set_var("XDG_ACTIVATION_TOKEN", &raw);
        }
        let log_path = crate::log::path();
        let before = std::fs::read_to_string(&log_path).unwrap_or_default();
        let before_count = before
            .lines()
            .filter(|line| line.contains("XDG_ACTIVATION_TOKEN: value is not text"))
            .count();
        assert_eq!(peek_env_token(), None);
        // A peek removes a non-text value, so a later peek, a take, or a
        // detached child does not log it again.
        assert!(std::env::var_os("XDG_ACTIVATION_TOKEN").is_none());
        assert_eq!(take_env_token(), None);
        let logged = std::fs::read_to_string(&log_path).unwrap();
        let lines = logged
            .lines()
            .filter(|line| line.contains("XDG_ACTIVATION_TOKEN: value is not text"))
            .count();
        assert_eq!(lines, before_count + 1, "{logged}");

        // Hide and the in-process HUD take without a peek, and still log once.
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var("XDG_ACTIVATION_TOKEN", &raw);
        }
        assert_eq!(take_env_token(), None);
        let logged = std::fs::read_to_string(&log_path).unwrap();
        let lines = logged
            .lines()
            .filter(|line| line.contains("XDG_ACTIVATION_TOKEN: value is not text"))
            .count();
        assert_eq!(lines, before_count + 2, "{logged}");
    }
}
