//! Streamable HTTP for one panel run.
//!
//! `--listen` binds the address it is given and serves `/mcp`.
//! `--token-file` is the bearer token. The file is opened once with
//! `O_NOFOLLOW`, `O_NONBLOCK` and `O_CLOEXEC`, and `fstat` on that handle
//! requires a regular file of mode 0600 owned by this user. A trailing CR LF
//! or LF is dropped. The read stops at 4 KiB.
//! `--tracker` is the copy `VISSUE_ROOT` names, and its commits fold back
//! with `git fetch` and `git merge`.
//! A present `Origin` outside the allow list is 403 before the bearer check
//! and before the path check. A loopback bind allows a loopback `Origin`.
//! `SIGTERM`, `SIGINT` and `SIGHUP` stop accepting. The call in progress
//! writes its result, the batch window's notes are flushed, and the process
//! exits 0.

use std::convert::Infallible;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use anyhow::Context as _;
use bytes::Bytes;
use http_body_util::{combinators::BoxBody, BodyExt, Full};
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{header, HeaderMap, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use hyper_util::server::graceful::GracefulShutdown;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;

type ReplyBody = BoxBody<Bytes, Infallible>;
type McpService = StreamableHttpService<super::server::LjosService, LocalSessionManager>;

const TOKEN_CAP: u64 = 4096;

/// The token in `--token-file`.
///
/// The file is opened once with `O_NOFOLLOW`, `O_NONBLOCK` and `O_CLOEXEC`.
/// `fstat` on that handle requires a regular file, mode 0600 with no set-id
/// or sticky bit, and the user running this process. A symlink is `ELOOP`.
/// A fifo returns at once and is refused. The bytes are read from the same
/// handle. A trailing CR LF or LF is dropped.
pub(crate) fn read_token(path: &Path) -> anyhow::Result<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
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

/// The service `stdio` serves, behind `rmcp`'s Streamable HTTP handler.
fn mcp_service(hosts: &[String], origins: &[String]) -> McpService {
    let config = StreamableHttpServerConfig::default()
        .enforce_origin_validation()
        .with_allowed_hosts(hosts.iter().cloned())
        .with_allowed_origins(origins.iter().cloned());
    StreamableHttpService::new(
        || {
            Ok(super::server::LjosService(
                super::server::LjosServer::from_env(),
            ))
        },
        Arc::new(LocalSessionManager::default()),
        config,
    )
}

/// Keeps this request's queue place until the response body is dropped.
/// `call_tool` keeps the same place until the handler returns, and the
/// place leaves the queue when both are gone.
struct HeldBody {
    inner: ReplyBody,
    permit: Option<super::server::OrderPermit>,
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

fn hold_permit(
    response: Response<ReplyBody>,
    permit: Option<super::server::OrderPermit>,
) -> Response<ReplyBody> {
    let (parts, body) = response.into_parts();
    let held = HeldBody {
        inner: body,
        permit,
    };
    Response::from_parts(parts, held.boxed())
}

async fn buffered(
    req: Request<Incoming>,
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
    let (body, permit) = match super::server::prepare_ordered_body(&bytes) {
        Some((rewritten, permit)) => (Bytes::from(rewritten), Some(permit)),
        None => (bytes, None),
    };
    Ok((Request::from_parts(parts, Full::new(body)), permit))
}

async fn dispatch(
    service: Arc<McpService>,
    token: Arc<Vec<u8>>,
    origins: Arc<Vec<String>>,
    req: Request<Incoming>,
) -> Response<ReplyBody> {
    super::lifetime::note_request();
    if origin_rejected(req.headers(), &origins) {
        return plain(StatusCode::FORBIDDEN, AuthHeader::None, b"forbidden\n");
    }
    match bearer(req.headers(), &token) {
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
    let (req, permit) = match buffered(req).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    let response = service.handle(req).await;
    hold_permit(response, permit)
}

/// Bind `addr` and serve until `SIGTERM`, `SIGINT`, `SIGHUP`, or an accept
/// error other than `Interrupted`.
///
/// That event stops the accept loop. Connections already accepted run to
/// completion and write their results. The batch window's notes are flushed
/// after that, and the function returns so the process can exit 0.
pub(crate) async fn serve(
    addr: SocketAddr,
    hosts: &[String],
    token: Vec<u8>,
) -> anyhow::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    ljos_cli::shield_tool_children();
    let _book_finish = super::arm_server();
    let listener = TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;
    ljos_cli::say!("ljos-mcp listening on {bound}");
    #[expect(
        clippy::disallowed_methods,
        reason = "flushes the `ljos-mcp` listening line a waiting client reads"
    )]
    let _ = std::io::stderr().flush();

    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let origins = allowed_origins(addr.ip().is_loopback(), hosts);
    let service = Arc::new(mcp_service(hosts, &origins));
    let token = Arc::new(token);
    let origins = Arc::new(origins);
    let graceful = GracefulShutdown::new();
    const MAX_HTTP_CONNECTIONS: usize = 64;
    let conn_limit = Arc::new(tokio::sync::Semaphore::new(MAX_HTTP_CONNECTIONS));

    loop {
        let permit = tokio::select! {
            biased;
            _ = term.recv() => break,
            _ = interrupt.recv() => break,
            _ = hangup.recv() => break,
            permit = Arc::clone(&conn_limit).acquire_owned() => match permit {
                Ok(permit) => permit,
                Err(_) => break,
            },
        };
        let accepted = tokio::select! {
            biased;
            _ = term.recv() => None,
            _ = interrupt.recv() => None,
            _ = hangup.recv() => None,
            accepted = listener.accept() => Some(accepted),
        };
        let Some(accepted) = accepted else {
            drop(permit);
            break;
        };
        let (stream, _) = match accepted {
            Ok(pair) => pair,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {
                drop(permit);
                continue;
            }
            Err(err) => {
                ljos_cli::say!("ljos-mcp stopped accepting: {err}");
                drop(permit);
                break;
            }
        };
        let _ = stream.set_nodelay(true);
        let io = TokioIo::new(stream);
        let service = Arc::clone(&service);
        let token = Arc::clone(&token);
        let origins = Arc::clone(&origins);
        let svc = service_fn(move |req| {
            let service = Arc::clone(&service);
            let token = Arc::clone(&token);
            let origins = Arc::clone(&origins);
            async move { Ok::<_, Infallible>(dispatch(service, token, origins, req).await) }
        });
        let conn = http1::Builder::new().serve_connection(io, svc);
        let watched = graceful.watch(conn);
        tokio::spawn(async move {
            let _permit = permit;
            let _ = watched.await;
        });
    }

    drop(listener);
    let _ = tokio::time::timeout(super::lifetime::settle_window(), graceful.shutdown()).await;
    let _ = tokio::task::spawn_blocking(ljos_cli::flush_held_tracker_writes).await;
    ljos_cli::retire_seat(ljos_cli::runner_pid());
    Ok(())
}
