//! Streamable HTTP: one server for every window of a machine, or for one
//! panel run.
//!
//! `--listen` binds the address it is given and serves `/mcp`. A socket the
//! process was started with is used in place of a new one: see
//! [`inherited_socket`].
//! `--token-file` is the bearer token. The file is opened once with
//! `O_NOFOLLOW`, `O_NONBLOCK` and `O_CLOEXEC`, and `fstat` on that handle
//! requires a regular file of mode 0600 owned by this user. A trailing CR LF
//! or LF is dropped. The read stops at 4 KiB.
//! `--tracker` is the copy `VISSUE_ROOT` names, and its commits fold back
//! with `git fetch` and `git merge`.
//! A present `Origin` outside the allow list is 403 before the bearer check
//! and before the path check. A loopback bind allows a loopback `Origin`.
//! `SIGTERM`, `SIGINT` and `SIGHUP` stop accepting. The call in progress
//! writes its result, the streams clients hold open are ended, the batch
//! window's notes are flushed, and the process exits 0.
//! When an install puts a new binary in this one's place, the server closes
//! the same way at the first moment without a request, and the new binary
//! takes over the process and its socket.

use std::convert::Infallible;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::os::fd::{AsRawFd as _, FromRawFd as _, IntoRawFd as _, RawFd};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use anyhow::Context as _;
use bytes::Bytes;
use http_body_util::{combinators::BoxBody, BodyExt, Full};
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{header, HeaderMap, Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::sync::{watch, Semaphore};

type ReplyBody = BoxBody<Bytes, Infallible>;
type McpService = StreamableHttpService<super::server::LjosService, LocalSessionManager>;

const TOKEN_CAP: u64 = 4096;

/// Connections served at once. A window keeps one open for what the server
/// sends on its own and opens another for each call, so this leaves room for
/// well over a hundred windows. `main` raises the open-file limit above it.
const MAX_CONNECTIONS: usize = 512;

/// How long a connection may stay open without a request on it. HTTP clients
/// commonly keep an unused connection 90 seconds for the next call. Closing
/// later than they do means a call is not written to a closing connection.
const IDLE_CONNECTION: Duration = Duration::from_secs(120);

/// How often the server looks for a new binary in its place.
const LOOK_FOR_BINARY: Duration = Duration::from_secs(5);

/// The header that carries a client's session.
const SESSION_HEADER: &str = "mcp-session-id";

/// The token in `--token-file`.
///
/// The file is opened once with `O_NOFOLLOW`, `O_NONBLOCK` and `O_CLOEXEC`.
/// `fstat` on that handle requires a regular file, mode 0600 with no set-id
/// or sticky bit, and the user running this process. A symlink is `ELOOP`.
/// A fifo returns at once and is refused. The bytes are read from the same
/// handle. A trailing CR LF or LF is dropped.
pub(crate) fn read_token(path: &Path) -> anyhow::Result<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    #[expect(
        clippy::disallowed_methods,
        reason = "opens the token file with O_NOFOLLOW, which File::open cannot set"
    )]
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path);
    let file = match opened {
        Ok(file) => file,
        Err(err) if err.raw_os_error() == Some(libc::ELOOP) => {
            anyhow::bail!("`--token-file` {} is a symlink", path.display());
        }
        Err(err) => {
            return Err(err).with_context(|| format!("`--token-file` {}", path.display()));
        }
    };
    // SAFETY: `file` is open and `st` is a writable `stat` buffer. `fstat`
    // fills that buffer from the descriptor.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(file.as_raw_fd(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error())
            .with_context(|| format!("`--token-file` {}", path.display()));
    }
    if (st.st_mode & libc::S_IFMT) != libc::S_IFREG {
        anyhow::bail!("`--token-file` {} is not a regular file", path.display());
    }
    let mode = st.st_mode & 0o7777;
    if mode != 0o600 {
        anyhow::bail!(
            "`--token-file` {} is mode {mode:04o}, and the token file is mode 0600",
            path.display()
        );
    }
    let owner = st.st_uid;
    // SAFETY: `geteuid` reads the process credential and takes no pointer.
    let me = unsafe { libc::geteuid() };
    if owner != me {
        anyhow::bail!(
            "`--token-file` {} is owned by {owner}, and this process runs as {me}",
            path.display()
        );
    }
    let len = u64::try_from(st.st_size).unwrap_or(u64::MAX);
    if len > TOKEN_CAP {
        anyhow::bail!(
            "`--token-file` {} is {len} bytes, and the token file is at most {TOKEN_CAP} bytes",
            path.display()
        );
    }
    let mut token = Vec::new();
    file.take(TOKEN_CAP)
        .read_to_end(&mut token)
        .with_context(|| format!("`--token-file` {}", path.display()))?;
    if token.last() == Some(&b'\n') {
        token.pop();
        if token.last() == Some(&b'\r') {
            token.pop();
        }
    }
    if token.is_empty() {
        anyhow::bail!("`--token-file` {} is empty", path.display());
    }
    Ok(token)
}

/// Both sides are hashed, then the digests are compared in constant time.
fn tokens_match(expected: &[u8], presented: &[u8]) -> bool {
    let left = Sha256::digest(expected);
    let right = Sha256::digest(presented);
    bool::from(left.as_slice().ct_eq(right.as_slice()))
}

/// How `Authorization` arrived.
enum Bearer {
    /// The request carries no `Authorization` header.
    Absent,
    /// The header is repeated or malformed. RFC 6750 calls this `invalid_request`.
    Malformed,
    /// A credential was presented and it does not match the token.
    Mismatch,
    Ok,
}

/// `Authorization: Bearer` with one space. A missing header is [`Bearer::Absent`].
/// A second header or a malformed value is [`Bearer::Malformed`]. A token that
/// does not match is [`Bearer::Mismatch`].
fn bearer(headers: &HeaderMap, expected: &[u8]) -> Bearer {
    let mut presented = None;
    for value in headers.get_all(header::AUTHORIZATION) {
        if presented.is_some() {
            return Bearer::Malformed;
        }
        presented = Some(value);
    }
    let Some(value) = presented else {
        return Bearer::Absent;
    };
    let Ok(text) = value.to_str() else {
        return Bearer::Malformed;
    };
    let Some((scheme, rest)) = text.split_once(' ') else {
        return Bearer::Malformed;
    };
    if !scheme.eq_ignore_ascii_case("Bearer") || rest.is_empty() || rest.contains([' ', '\t']) {
        return Bearer::Malformed;
    }
    if tokens_match(expected, rest.as_bytes()) {
        Bearer::Ok
    } else {
        Bearer::Mismatch
    }
}

enum AuthHeader {
    None,
    /// RFC 6750: a request with no credentials carries no error code.
    Challenge,
    /// RFC 6750: a presented token that fails carries `error="invalid_token"`.
    Invalid,
    /// RFC 6750 section 3.1: a repeated or malformed header is `invalid_request`.
    Malformed,
}

fn plain(status: StatusCode, auth: AuthHeader, body: &'static [u8]) -> Response<ReplyBody> {
    let mut response = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8");
    response = match auth {
        AuthHeader::None => response,
        AuthHeader::Challenge => {
            response.header(header::WWW_AUTHENTICATE, "Bearer realm=\"ljos-mcp\"")
        }
        AuthHeader::Invalid => response.header(
            header::WWW_AUTHENTICATE,
            "Bearer realm=\"ljos-mcp\", error=\"invalid_token\"",
        ),
        AuthHeader::Malformed => response.header(
            header::WWW_AUTHENTICATE,
            "Bearer realm=\"ljos-mcp\", error=\"invalid_request\"",
        ),
    };
    response
        .body(Full::new(Bytes::from_static(body)).boxed())
        .expect("plain response")
}

/// Origins the listener allows. The same list is passed to `rmcp`.
///
/// A loopback bind allows `http://127.0.0.1:*`, `http://localhost:*` and
/// `http://[::1]:*`. Every other bind follows a host the `Host` check already
/// allows, on `http` and `https`. `:*` matches any port, which is `rmcp`'s
/// rule for that suffix.
fn allowed_origins(loopback: bool, hosts: &[String]) -> Vec<String> {
    let mut origins = Vec::new();
    let mut push = |origin: String| {
        if !origins.iter().any(|have| have == &origin) {
            origins.push(origin);
        }
    };
    if loopback {
        push("http://127.0.0.1:*".to_string());
        push("http://localhost:*".to_string());
        push("http://[::1]:*".to_string());
        return origins;
    }
    for host in hosts {
        let host = origin_host(host);
        push(format!("http://{host}:*"));
        push(format!("https://{host}:*"));
    }
    origins
}

/// Host half of an allow-list origin.
///
/// A trailing `:port` is omitted. The entry adds `:*`, and that suffix is
/// any port. Brackets go around a host that parses as an IPv6 address.
fn origin_host(host: &str) -> String {
    let name = host_without_port(host);
    let bare = name
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'))
        .unwrap_or(name);
    if bare.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{bare}]")
    } else {
        name.to_string()
    }
}

/// `example.com:8080` and `[::1]:8080` drop the port. An IPv6 literal with
/// no brackets and no port stays whole.
fn host_without_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
        if let Some((name, port)) = rest.rsplit_once("]:") {
            if port.parse::<u16>().is_ok() {
                let end = name.len() + 2;
                return &host[..end];
            }
        }
        return host;
    }
    if host.parse::<std::net::Ipv6Addr>().is_ok() {
        return host;
    }
    if let Some((name, port)) = host.rsplit_once(':') {
        if port.parse::<u16>().is_ok() {
            return name;
        }
    }
    host
}

/// Whether a present `Origin` fails the allow list `rmcp` is given.
/// A missing `Origin` is allowed.
fn origin_rejected(headers: &HeaderMap, allowed: &[String]) -> bool {
    let mut values = headers.get_all(header::ORIGIN).iter();
    let Some(value) = values.next() else {
        return false;
    };
    if values.next().is_some() {
        return true;
    }
    let Ok(text) = value.to_str() else {
        return true;
    };
    !origin_allowed(text, allowed)
}

fn origin_allowed(value: &str, allowed: &[String]) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    if value.eq_ignore_ascii_case("null") {
        return allowed.iter().any(|item| item.eq_ignore_ascii_case("null"));
    }
    let Ok(uri) = value.parse::<hyper::http::Uri>() else {
        return false;
    };
    let Some(scheme) = uri.scheme_str() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    if authority.as_str().contains('@') {
        return false;
    }
    let host = authority
        .host()
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    let port = authority.port_u16();
    allowed
        .iter()
        .any(|raw| origin_entry_matches(raw, scheme, &host, port))
}

fn origin_entry_matches(raw: &str, scheme: &str, host: &str, port: Option<u16>) -> bool {
    let raw = raw.trim();
    let (raw, any_port) = match raw.strip_suffix(":*") {
        Some(base) => (base, true),
        None => (raw, false),
    };
    let Ok(uri) = raw.parse::<hyper::http::Uri>() else {
        return false;
    };
    let Some(allowed_scheme) = uri.scheme_str() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    let allowed_host = authority
        .host()
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    if !allowed_scheme.eq_ignore_ascii_case(scheme) || allowed_host != host {
        return false;
    }
    if any_port {
        return true;
    }
    let allowed_port = authority
        .port_u16()
        .or_else(|| default_port(allowed_scheme));
    let origin_port = port.or_else(|| default_port(scheme));
    allowed_port == origin_port
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    }
}

/// The service `stdio` serves, behind `rmcp`'s Streamable HTTP handler, and
/// the call that ends every session with the stream it holds open.
fn mcp_service(hosts: &[String], origins: &[String]) -> (McpService, impl FnOnce()) {
    let config = StreamableHttpServerConfig::default()
        .enforce_origin_validation()
        .with_allowed_hosts(hosts.iter().cloned())
        .with_allowed_origins(origins.iter().cloned());
    let sessions = config.cancellation_token.clone();
    let service = StreamableHttpService::new(
        || {
            Ok(super::server::LjosService(
                super::server::LjosServer::from_env(),
            ))
        },
        Arc::new(LocalSessionManager::default()),
        config,
    );
    (service, move || sessions.cancel())
}

/// The requests whose answer has not been written. The stream a client opens
/// with `GET` for the server's own messages is left out: it has no end.
#[derive(Clone)]
struct Requests(Arc<watch::Sender<usize>>);

impl Requests {
    fn new() -> Self {
        Self(Arc::new(watch::Sender::new(0)))
    }

    fn enter(&self) -> Running {
        self.0.send_modify(|count| *count += 1);
        Running(self.clone())
    }

    fn none(&self) -> bool {
        *self.0.borrow() == 0
    }

    async fn finished(&self) {
        // The sender is `self`, so the channel stays open while this waits.
        let _ = self.0.subscribe().wait_for(|count| *count == 0).await;
    }
}

/// One request in [`Requests`], until this is dropped.
struct Running(Requests);

impl Drop for Running {
    fn drop(&mut self) {
        self.0 .0.send_modify(|count| *count -= 1);
    }
}

/// Keeps this request's queue place and its place in [`Requests`] until the
/// response body is dropped. `call_tool` keeps the same queue place until the
/// handler returns, and the place leaves the queue when both are gone.
struct HeldBody {
    inner: ReplyBody,
    permit: Option<super::server::OrderPermit>,
    _running: Option<Running>,
}

impl Body for HeldBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        Pin::new(&mut self.get_mut().inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for HeldBody {
    fn drop(&mut self) {
        drop(self.permit.take());
    }
}

fn hold_until_written(
    response: Response<ReplyBody>,
    permit: Option<super::server::OrderPermit>,
    running: Option<Running>,
) -> Response<ReplyBody> {
    let (parts, body) = response.into_parts();
    let held = HeldBody {
        inner: body,
        permit,
        _running: running,
    };
    Response::from_parts(parts, held.boxed())
}

/// Read the body and queue its call. `connection` names the client: see
/// [`connection_name`].
async fn buffered(
    req: Request<Incoming>,
    connection: String,
) -> Result<(Request<Full<Bytes>>, Option<super::server::OrderPermit>), Response<ReplyBody>> {
    const CAP: usize = 4 * 1024 * 1024;
    if req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<usize>().ok())
        .is_some_and(|len| len > CAP)
    {
        return Err(plain(
            StatusCode::PAYLOAD_TOO_LARGE,
            AuthHeader::None,
            b"payload too large\n",
        ));
    }
    let (parts, body) = req.into_parts();
    let limited = http_body_util::Limited::new(body, CAP);
    let collected = match limited.collect().await {
        Ok(collected) => collected,
        Err(err)
            if err
                .downcast_ref::<http_body_util::LengthLimitError>()
                .is_some() =>
        {
            return Err(plain(
                StatusCode::PAYLOAD_TOO_LARGE,
                AuthHeader::None,
                b"payload too large\n",
            ));
        }
        Err(_) => {
            return Err(plain(
                StatusCode::BAD_REQUEST,
                AuthHeader::None,
                b"bad request\n",
            ));
        }
    };
    let bytes = collected.to_bytes();
    let (body, permit) = match super::server::prepare_ordered_body(&bytes, connection) {
        Some((rewritten, permit)) => (Bytes::from(rewritten), Some(permit)),
        None => (bytes, None),
    };
    Ok((Request::from_parts(parts, Full::new(body)), permit))
}

/// The client a request belongs to: its session, else its own connection. A
/// protocol version without sessions names none, and one connection carries
/// one request at a time.
fn connection_name(headers: &HeaderMap, peer: SocketAddr) -> String {
    headers
        .get(SESSION_HEADER)
        .and_then(|value| value.to_str().ok())
        .map_or_else(|| peer.to_string(), str::to_string)
}

/// What every connection of one server shares.
struct Shared {
    service: McpService,
    token: Vec<u8>,
    origins: Vec<String>,
    requests: Requests,
}

async fn dispatch(
    shared: &Shared,
    peer: SocketAddr,
    req: Request<Incoming>,
) -> Response<ReplyBody> {
    super::lifetime::note_request();
    if origin_rejected(req.headers(), &shared.origins) {
        return plain(StatusCode::FORBIDDEN, AuthHeader::None, b"forbidden\n");
    }
    match bearer(req.headers(), &shared.token) {
        Bearer::Absent => {
            return plain(
                StatusCode::UNAUTHORIZED,
                AuthHeader::Challenge,
                b"unauthorized\n",
            );
        }
        Bearer::Malformed => {
            return plain(
                StatusCode::BAD_REQUEST,
                AuthHeader::Malformed,
                b"bad request\n",
            );
        }
        Bearer::Mismatch => {
            return plain(
                StatusCode::UNAUTHORIZED,
                AuthHeader::Invalid,
                b"unauthorized\n",
            );
        }
        Bearer::Ok => {}
    }
    if req.uri().path() != "/mcp" {
        return plain(StatusCode::NOT_FOUND, AuthHeader::None, b"not found\n");
    }
    let running = (req.method() != Method::GET).then(|| shared.requests.enter());
    let connection = connection_name(req.headers(), peer);
    let (req, permit) = match buffered(req, connection).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    let response = shared.service.handle(req).await;
    hold_until_written(response, permit, running)
}

/// The first descriptor `LISTEN_FDS` counts from.
const LISTEN_FD: RawFd = 3;

/// The variables a service manager names passed sockets with.
const LISTEN_VARS: [&str; 4] = [
    "LISTEN_PID",
    "LISTEN_PIDFDID",
    "LISTEN_FDS",
    "LISTEN_FDNAMES",
];

/// Set or clear close-on-exec, so a program this one starts does not keep
/// the port open.
fn set_close_on_exec(fd: RawFd, on: bool) -> std::io::Result<()> {
    let flags = if on { libc::FD_CLOEXEC } else { 0 };
    // SAFETY: `F_SETFD` takes the descriptor and an integer, no pointer.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, flags) } == -1 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// The listening socket this process was started with, by the `LISTEN_FDS`
/// protocol of `sd_listen_fds(3)`: from a systemd socket unit, or from the
/// server whose place it took ([`Replacement::run`]). `None` when it was
/// handed none.
///
/// The variables are removed, so no program this one starts reads them. Call
/// this on the main thread before the runtime starts.
///
/// # Errors
///
/// More than one socket was passed, or one that listens on another address
/// than `--listen` names.
pub(crate) fn inherited_socket(addr: SocketAddr) -> anyhow::Result<Option<std::net::TcpListener>> {
    let passed = std::env::var("LISTEN_FDS").ok();
    let owner = std::env::var("LISTEN_PID").ok();
    for name in LISTEN_VARS {
        // SAFETY: this runs on the main thread before the runtime starts,
        // so no other thread is reading the environment.
        unsafe { std::env::remove_var(name) };
    }
    if owner.and_then(|pid| pid.parse().ok()) != Some(std::process::id()) {
        return Ok(None);
    }
    match passed.and_then(|count| count.parse::<u32>().ok()) {
        None | Some(0) => return Ok(None),
        Some(1) => {}
        Some(count) => {
            anyhow::bail!("`LISTEN_FDS` passes {count} sockets, and `--listen` takes one")
        }
    }
    set_close_on_exec(LISTEN_FD, true).context("the socket `LISTEN_FDS` passes")?;
    #[expect(
        clippy::disallowed_methods,
        reason = "takes the listening socket this process was started with"
    )]
    // SAFETY: the protocol hands this process descriptor 3 as its own, and
    // the variables that name it are gone, so nothing takes it twice.
    let socket = unsafe { std::net::TcpListener::from_raw_fd(LISTEN_FD) };
    let bound = socket
        .local_addr()
        .context("the socket `LISTEN_FDS` passes")?;
    let any_port = addr.port() == 0 && bound.ip() == addr.ip();
    if bound != addr && !any_port {
        anyhow::bail!("`LISTEN_FDS` passes a socket on {bound}, and `--listen` names {addr}");
    }
    socket.set_nonblocking(true)?;
    Ok(Some(socket))
}

/// A new binary in this one's place, and the socket it is to serve.
pub(crate) struct Replacement {
    program: PathBuf,
    socket: std::net::TcpListener,
}

impl Replacement {
    /// Run the new binary in this process with the same arguments. Clients
    /// that connect meanwhile wait in the socket's queue, and a service
    /// manager sees no restart. Returns only when the program does not start.
    pub(crate) fn run(self) -> anyhow::Error {
        use std::os::unix::process::CommandExt as _;
        let socket = self.socket.into_raw_fd();
        if socket != LISTEN_FD {
            // SAFETY: both are plain descriptors of this process. What held
            // number 3 belongs to this program, which is about to end.
            if unsafe { libc::dup2(socket, LISTEN_FD) } == -1 {
                return std::io::Error::last_os_error().into();
            }
        }
        if let Err(err) = set_close_on_exec(LISTEN_FD, false) {
            return err.into();
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "runs the installed `ljos-mcp` in this process's place"
        )]
        let err = std::process::Command::new(&self.program)
            .args(std::env::args_os().skip(1))
            .env("LISTEN_FDS", "1")
            .env("LISTEN_PID", std::process::id().to_string())
            .exec();
        anyhow::Error::new(err).context(format!("start {}", self.program.display()))
    }
}

/// Whether `program` starts here and takes a passed socket. A copy still
/// being written does not start, and a version without [`inherited_socket`]
/// would find its port taken.
fn takes_socket(program: &Path) -> bool {
    program.to_str().is_some_and(|program| {
        ljos_cli::run_for(program, &["--help"], Duration::from_secs(5))
            .is_ok_and(|said| said.stdout.contains("LISTEN_FDS"))
    })
}

/// Why the server stops accepting.
enum End {
    Stopped,
    Replaced(PathBuf),
}

/// The three signals that stop the server.
struct Signals {
    term: tokio::signal::unix::Signal,
    interrupt: tokio::signal::unix::Signal,
    hangup: tokio::signal::unix::Signal,
}

impl Signals {
    fn new() -> std::io::Result<Self> {
        use tokio::signal::unix::{signal, SignalKind};
        Ok(Self {
            term: signal(SignalKind::terminate())?,
            interrupt: signal(SignalKind::interrupt())?,
            hangup: signal(SignalKind::hangup())?,
        })
    }

    async fn any(&mut self) {
        tokio::select! {
            _ = self.term.recv() => {}
            _ = self.interrupt.recv() => {}
            _ = self.hangup.recv() => {}
        }
    }
}

/// Wait for a stop signal, or for a moment without a request once a new
/// binary is in this one's place.
async fn ending(mut signals: Signals, requests: Requests) -> End {
    let mut look = tokio::time::interval(LOOK_FOR_BINARY);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            () = signals.any() => return End::Stopped,
            _ = look.tick() => {}
        }
        let Some(program) = super::server::replaced_binary() else {
            continue;
        };
        let asked = program.clone();
        let ready = tokio::task::spawn_blocking(move || takes_socket(&asked)).await;
        if ready.unwrap_or(false) && requests.none() {
            return End::Replaced(program);
        }
    }
}

/// Serve `addr` until `SIGTERM`, `SIGINT`, `SIGHUP`, an accept error other
/// than `Interrupted`, or a new binary in this one's place, which is returned
/// with the socket.
///
/// That event stops the accept loop. Connections already accepted write the
/// answers they owe. The streams clients hold open have no end, so they are
/// ended once those answers are out. The batch window's notes are flushed
/// after that, and the function returns so the process can exit 0.
pub(crate) async fn serve(
    addr: SocketAddr,
    socket: Option<std::net::TcpListener>,
    hosts: &[String],
    token: Vec<u8>,
) -> anyhow::Result<Option<Replacement>> {
    ljos_cli::shield_tool_children();
    let _book_finish = super::arm_server();
    let listener = match socket {
        Some(socket) => TcpListener::from_std(socket)?,
        None => TcpListener::bind(addr).await?,
    };
    let bound = listener.local_addr()?;
    let signals = Signals::new()?;
    ljos_cli::say!("ljos-mcp listening on {bound}");
    #[expect(
        clippy::disallowed_methods,
        reason = "flushes the `ljos-mcp` listening line a waiting client reads"
    )]
    let _ = std::io::stderr().flush();

    let origins = allowed_origins(addr.ip().is_loopback(), hosts);
    let (service, end_sessions) = mcp_service(hosts, &origins);
    let requests = Requests::new();
    let shared = Arc::new(Shared {
        service,
        token,
        origins,
        requests: requests.clone(),
    });
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(IDLE_CONNECTION);
    let graceful = GracefulShutdown::new();
    let free = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut ending = std::pin::pin!(ending(signals, requests.clone()));

    let end = loop {
        let permit = tokio::select! {
            biased;
            end = &mut ending => break end,
            permit = Arc::clone(&free).acquire_owned() => match permit {
                Ok(permit) => permit,
                Err(_) => break End::Stopped,
            },
        };
        let accepted = tokio::select! {
            biased;
            end = &mut ending => break end,
            accepted = listener.accept() => accepted,
        };
        let (stream, peer) = match accepted {
            Ok(pair) => pair,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => {
                ljos_cli::say!("ljos-mcp stopped accepting: {err}");
                break End::Stopped;
            }
        };
        let _ = stream.set_nodelay(true);
        let shared = Arc::clone(&shared);
        let answer = service_fn(move |req| {
            let shared = Arc::clone(&shared);
            async move { Ok::<_, Infallible>(dispatch(&shared, peer, req).await) }
        });
        let watched = graceful.watch(http.serve_connection(TokioIo::new(stream), answer));
        tokio::spawn(async move {
            let _permit = permit;
            let _ = watched.await;
        });
    };

    let replacement = match end {
        End::Stopped => {
            drop(listener);
            None
        }
        End::Replaced(program) => Some(Replacement {
            program,
            socket: listener.into_std()?,
        }),
    };
    let closed = async {
        tokio::join!(graceful.shutdown(), async {
            requests.finished().await;
            end_sessions();
        });
    };
    let _ = tokio::time::timeout(super::lifetime::settle_window(), closed).await;
    let _ = tokio::task::spawn_blocking(ljos_cli::flush_held_tracker_writes).await;
    ljos_cli::retire_seat(ljos_cli::runner_pid());
    Ok(replacement)
}
