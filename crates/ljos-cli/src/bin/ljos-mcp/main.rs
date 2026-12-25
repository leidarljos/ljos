//! `ljos-mcp`: the one seat over the Model Context Protocol.
//!
//! `--listen ADDR:PORT` serves the same tools over Streamable HTTP at `/mcp`.
//! Agents load this instead of the four habitat servers. Each habitat
//! keeps its own crate: a write goes to the pack over HTTP the way the command line's
//! does, and everything else execs the habitat's own binary and hands back
//! what it said. What this adds over execing `ljos` per call is the protocol
//! doing its job: a tool says whether it writes, an answer is typed, a habitat
//! that refused is an error rather than a success carrying the word "error",
//! the cards are resources, and the sequences that cross the habitats are
//! prompts a person can pick.

mod http;
mod lifetime;
mod server;
mod shapes;

use anyhow::Context;
use rmcp::{transport::stdio, ServiceExt};

/// The process-state writer for this binary's tests. A seat a test
/// announced ends before the next test gets the lock.
#[cfg(test)]
#[must_use = "the environment and the announced seat are restored when this guard drops"]
struct ProcessLock {
    _env: ljos_test_boot::TestEnv,
}

#[cfg(test)]
impl Drop for ProcessLock {
    fn drop(&mut self) {
        ljos_cli::clear_announced_seat();
    }
}

#[cfg(test)]
fn process_lock() -> ProcessLock {
    ProcessLock {
        _env: ljos_test_boot::env_lock(),
    }
}

/// Print `--version` or `--help` and report that a flag was handled.
fn flag_line() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        ljos_cli::emit!("ljos-mcp {}", env!("CARGO_PKG_VERSION"));
        return true;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        ljos_cli::emit!("ljos-mcp {}", env!("CARGO_PKG_VERSION"));
        ljos_cli::tell!("Serve one seat over the Model Context Protocol.");
        ljos_cli::tell!(
            "With no `--listen`, read JSON-RPC from standard input and write it to standard output."
        );
        ljos_cli::tell!("`--listen ADDR:PORT` serves Streamable HTTP on `/mcp` at that address.");
        ljos_cli::tell!(
            "A socket a service manager passes by `LISTEN_FDS` is served in place of a new one."
        );
        ljos_cli::tell!(
            "`--token-file PATH` is the bearer token for `--listen`. The file is mode 0600, owned by this user, and a trailing CR LF or LF is dropped."
        );
        ljos_cli::tell!(
            "`--host NAME` is one `Host` value `--listen` allows. Repeat it for each extra name."
        );
        ljos_cli::tell!("`--seat NAME` is this process's seat, as `LJOS_SEAT` is.");
        ljos_cli::tell!("`--tracker DIR` is the tracker this process serves, as `VISSUE_ROOT` is.");
        ljos_cli::tell!(
            "A present `Origin` outside the allow list is 403. A loopback bind allows a loopback `Origin`."
        );
        ljos_cli::tell!(
            "`SIGTERM`, `SIGINT` and `SIGHUP` stop `--listen` accepting. The call in progress writes its result, the batch window's notes are flushed, and the process exits 0."
        );
        ljos_cli::tell!(
            "Once an install has put a new `ljos-mcp` in this one's place, `--listen` hands it the process and the socket at the first moment without a request."
        );
        ljos_cli::tell!("`--version`  print the version and exit");
        ljos_cli::tell!("`--help`     print this help and exit");
        return true;
    }
    false
}

/// What this process was asked to serve.
enum Invocation {
    /// JSON-RPC on standard input, the path a runner starts with no flags.
    Stdio {
        seat: Option<String>,
        tracker: Option<std::path::PathBuf>,
    },
    /// Streamable HTTP on one address, for the windows of a machine or for
    /// one panel run of a tracker copy.
    Listen {
        addr: std::net::SocketAddr,
        socket: Option<std::net::TcpListener>,
        hosts: Vec<String>,
        token: Vec<u8>,
        seat: Option<String>,
        tracker: Option<std::path::PathBuf>,
    },
}

/// Read `--listen`, `--token-file`, `--host`, `--seat` and `--tracker`.
///
/// `--version` and `--help` are already handled. On the stdio path an
/// unknown argument is ignored, which is what launchers already pass.
/// With `--listen`, `--token-file` or `--host`, an unknown argument refuses
/// to start.
fn parse_invocation() -> anyhow::Result<Invocation> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut listen: Option<String> = None;
    let mut token_file: Option<String> = None;
    let mut extra_hosts: Vec<String> = Vec::new();
    let mut seat: Option<String> = None;
    let mut tracker: Option<String> = None;
    let mut unknown: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        let (flag, inline) = split_flag(&args[index]);
        match flag {
            "--listen" => {
                let value = flag_value("--listen", &args, &mut index, inline)?;
                set_once("--listen", &mut listen, value)?;
            }
            "--token-file" => {
                let value = flag_value("--token-file", &args, &mut index, inline)?;
                set_once("--token-file", &mut token_file, value)?;
            }
            "--host" => {
                let value = flag_value("--host", &args, &mut index, inline)?;
                if value.trim().is_empty() {
                    anyhow::bail!("`--host` needs a name");
                }
                extra_hosts.push(value);
            }
            "--seat" => {
                let value = flag_value("--seat", &args, &mut index, inline)?;
                set_once("--seat", &mut seat, value)?;
            }
            "--tracker" => {
                let value = flag_value("--tracker", &args, &mut index, inline)?;
                set_once("--tracker", &mut tracker, value)?;
            }
            "--version" | "-V" | "--help" | "-h" => {
                anyhow::bail!("`{flag}` is handled before the server starts");
            }
            other if unknown.is_none() => {
                unknown = Some(other.to_string());
            }
            _ => {}
        }
        index += 1;
    }
    let http = listen.is_some() || token_file.is_some() || !extra_hosts.is_empty();
    if http {
        if let Some(other) = unknown {
            if other.starts_with('-') {
                anyhow::bail!("`ljos-mcp` does not read `{other}`");
            }
            anyhow::bail!("`ljos-mcp` takes flags, and `{other}` is a value with no flag");
        }
    }
    let seat = match seat {
        Some(value) => {
            let value = value.trim().to_string();
            if value.is_empty() {
                anyhow::bail!("`--seat` needs a name");
            }
            Some(value)
        }
        None => None,
    };
    let tracker = tracker.as_deref().map(canonical_tracker).transpose()?;
    if let Some(text) = listen {
        let Some(path) = token_file else {
            anyhow::bail!("`--listen` needs `--token-file`");
        };
        let token = http::read_token(std::path::Path::new(&path))?;
        let (addr, hosts) = parse_listen(&text, &extra_hosts)?;
        return Ok(Invocation::Listen {
            addr,
            socket: http::inherited_socket(addr)?,
            hosts,
            token,
            seat,
            tracker,
        });
    }
    if token_file.is_some() {
        anyhow::bail!("`--token-file` is read with `--listen`");
    }
    if !extra_hosts.is_empty() {
        anyhow::bail!("`--host` is read with `--listen`");
    }
    Ok(Invocation::Stdio { seat, tracker })
}

/// `--flag=value` or `--flag`.
fn split_flag(arg: &str) -> (&str, Option<&str>) {
    if let Some((name, value)) = arg.split_once('=') {
        if name.starts_with("--") && name.len() > 2 {
            return (name, Some(value));
        }
    }
    (arg, None)
}

fn flag_value(
    flag: &str,
    args: &[String],
    index: &mut usize,
    inline: Option<&str>,
) -> anyhow::Result<String> {
    if let Some(value) = inline {
        if value.is_empty() {
            anyhow::bail!("`{flag}` needs a value");
        }
        return Ok(value.to_string());
    }
    *index += 1;
    match args.get(*index) {
        Some(value) if !value.starts_with('-') => Ok(value.clone()),
        _ => anyhow::bail!("`{flag}` needs a value"),
    }
}

fn set_once(flag: &str, slot: &mut Option<String>, value: String) -> anyhow::Result<()> {
    if slot.is_some() {
        anyhow::bail!("`{flag}` is already set");
    }
    *slot = Some(value);
    Ok(())
}

/// One `ADDR:PORT`. A name that resolves to several addresses is refused,
/// so the process binds the address it was given.
fn parse_listen(
    text: &str,
    extra: &[String],
) -> anyhow::Result<(std::net::SocketAddr, Vec<String>)> {
    use std::net::ToSocketAddrs;
    let addr = if let Ok(addr) = text.parse() {
        addr
    } else {
        let mut addrs = text
            .to_socket_addrs()
            .with_context(|| format!("`--listen` {text}"))?;
        let Some(first) = addrs.next() else {
            anyhow::bail!("`--listen` {text} did not resolve");
        };
        if addrs.next().is_some() {
            anyhow::bail!(
                "`--listen` {text} resolves to more than one address, so pass one `ADDR:PORT`"
            );
        }
        first
    };
    Ok((addr, listen_hosts(text, addr, extra)))
}

/// Hosts the `Host` header may name.
///
/// A specified bind allows that address, and a loopback bind also allows
/// `localhost`. An unspecified bind (`0.0.0.0` or `::`) allows this
/// machine's hostnames and each `--host` value. The list stays in use.
fn listen_hosts(text: &str, addr: std::net::SocketAddr, extra: &[String]) -> Vec<String> {
    let mut hosts = Vec::new();
    if !addr.ip().is_unspecified() {
        push_host(&mut hosts, addr.ip().to_string());
    }
    if addr.ip().is_loopback() {
        push_host(&mut hosts, "localhost".to_string());
    }
    if let Some(name) = listen_name(text) {
        if name.parse::<std::net::IpAddr>().is_err() {
            push_host(&mut hosts, name.to_string());
        }
    }
    for host in extra {
        push_host(&mut hosts, host.clone());
    }
    if addr.ip().is_unspecified() {
        for name in machine_hostnames() {
            push_host(&mut hosts, name);
        }
    }
    if hosts.is_empty() {
        push_host(&mut hosts, "localhost".to_string());
    }
    hosts
}

fn push_host(hosts: &mut Vec<String>, host: String) {
    let host = host.trim().to_string();
    if host.is_empty() || hosts.iter().any(|have| have == &host) {
        return;
    }
    hosts.push(host);
}

/// The name `gethostname` reports, when it is a usable host name.
fn machine_hostnames() -> Vec<String> {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is a writable byte array of the length passed in.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return Vec::new();
    }
    let end = buf.iter().position(|byte| *byte == 0).unwrap_or(buf.len());
    let name = String::from_utf8_lossy(&buf[..end]).trim().to_string();
    if name.is_empty() {
        Vec::new()
    } else {
        vec![name]
    }
}

fn listen_name(text: &str) -> Option<&str> {
    if let Some(rest) = text.strip_prefix('[') {
        return rest.split_once("]:").map(|(host, _)| host);
    }
    text.rsplit_once(':').map(|(host, _)| host)
}

fn canonical_tracker(text: &str) -> anyhow::Result<std::path::PathBuf> {
    let path = std::path::PathBuf::from(text);
    let dir = std::fs::canonicalize(&path)
        .with_context(|| format!("`--tracker` {} is not a directory", path.display()))?;
    if !dir.is_dir() {
        anyhow::bail!("`--tracker` {} is not a directory", dir.display());
    }
    Ok(dir)
}

/// `LJOS_SEAT` and `VISSUE_ROOT` for this process, before any worker starts.
fn apply_place(seat: Option<&str>, tracker: Option<&std::path::Path>) {
    if let Some(seat) = seat {
        // SAFETY: this runs on the main thread before the runtime starts,
        // so no other thread is reading the environment.
        unsafe { std::env::set_var("LJOS_SEAT", seat) };
    }
    if let Some(tracker) = tracker {
        // SAFETY: this runs on the main thread before the runtime starts,
        // so no other thread is reading the environment.
        unsafe {
            std::env::set_var("VISSUE_ROOT", tracker);
            std::env::set_var("ISSUE_ROOT", tracker);
        }
    }
}

/// Both transports use this stack. The runtime default is 2 MiB per worker
/// and per blocking thread, and those stacks stay for the life of the process.
const WORKER_STACK: usize = 1024 * 1024;

/// Tool calls a shared server runs at once. Nine windows reach seven calls
/// in flight, and a call can take twenty seconds. A thread that has had no
/// call for two seconds ends.
const SHARED_CALLS: usize = 32;

fn runtime_builder(listening: bool) -> tokio::runtime::Builder {
    let mut builder = if listening {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        builder.worker_threads(2).max_blocking_threads(SHARED_CALLS);
        builder
    } else {
        let mut builder = tokio::runtime::Builder::new_current_thread();
        builder.max_blocking_threads(4);
        builder
    };
    builder
        .thread_stack_size(WORKER_STACK)
        .thread_keep_alive(std::time::Duration::from_secs(2))
        .enable_all();
    builder
}

fn runtime(listening: bool) -> std::io::Result<tokio::runtime::Runtime> {
    runtime_builder(listening).build()
}

/// Clients keep one server per thread for days, so an idle one must be
/// cheap. A tool's work runs on the blocking pool or blocks a worker for
/// one call, so two workers keep the stdin reader moving; the pool is
/// capped and its threads leave after a short idle.
///
/// Everything this binary writes is machine output and is never wrapped.
/// An error that ends the server is written as a `main` that returns
/// `Result` writes it, `Error: ` and its debug form, and the status is 1.
fn main() {
    ljos_cli::output::set_output_kind(ljos_cli::output::Kind::Machine);
    ljos_cli::output::install_panic_hook();
    ljos_cli::idle_drop::return_free_ends();
    let _ = ljos_cli::raise_open_file_limit();
    if let Err(err) = run() {
        ljos_cli::output::say_error(&err);
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    // `--version` and `--help` leave before the runtime, the seat env, a
    // pack connection or a read of stdin. A doctor probe and a wrapper
    // that execs this binary both stop here.
    if flag_line() {
        return Ok(());
    }
    let invocation = parse_invocation()?;
    let (seat, tracker, listening) = match &invocation {
        Invocation::Stdio { seat, tracker } => (seat.as_deref(), tracker.as_deref(), false),
        Invocation::Listen { seat, tracker, .. } => (seat.as_deref(), tracker.as_deref(), true),
    };
    apply_place(seat, tracker);
    let runtime = runtime(listening)?;
    let ended = match invocation {
        Invocation::Stdio { .. } => runtime.block_on(serve()).map(|()| None),
        Invocation::Listen {
            addr,
            socket,
            hosts,
            token,
            ..
        } => runtime.block_on(http::serve(addr, socket, &hosts, token)),
    };
    // Stdin is read on a blocking thread. After the parent dies with stdin
    // still open that read never returns, and a plain drop would wait on it.
    // A write still inside its own file or pack call is not that read: the
    // cap then has to outlast the call, or the process exit cuts the write.
    // `--listen` has already drained its connections. The same cap covers a
    // call that is still inside the runtime.
    let cap = if listening || ljos_cli::bookkeep::durable_pending() {
        lifetime::settle_window()
    } else {
        std::time::Duration::from_secs(2)
    };
    runtime.shutdown_timeout(cap);
    match ended? {
        Some(replacement) => Err(replacement.run()),
        None => Ok(()),
    }
}

/// The seat, the parent watch and the idle work both transports start with.
fn arm_server() -> ljos_cli::bookkeep::ShutdownFinish {
    // `initialize` and `tools/list` run before the tracker, the pack, a
    // login shell or a seat file. A missing tracker is a tool error. A
    // configured MCP command is checked by `ljos doctor`, not here: that
    // check can start a login shell.
    ljos_cli::config_diag::emit();
    // One process is one connection. A later seat argument cannot mint a
    // second session for a ballot.
    ljos_cli::ballot_sig::pin_connection_session(None);
    lifetime::watch_parent();
    // Starting the server is a run of this version: refresh skills and
    // runner env files ljos wrote.
    ljos_cli::runner_skills::refresh_on_new_version();
    ljos_cli::runner_env::refresh_on_new_version();
    ljos_cli::bookkeep::spawn_idle_finish();
    ljos_cli::idle_drop::spawn_idle_drop();
    // Dropped when the process returns, including after the client closes.
    // A name, not `let _`, so the finish runs at the end of main.
    ljos_cli::bookkeep::ShutdownFinish
}

async fn serve() -> anyhow::Result<()> {
    let _book_finish = arm_server();
    // The order is the order the lines are read. rmcp then runs each call on
    // its own task, which the runtime may poll newest first.
    let (read, write) = stdio();
    let running = server::LjosService(server::LjosServer::from_env())
        .serve((
            server::InboundOrder::new(read),
            server::OutboundOrder::new(write),
        ))
        .await?;
    let ended = running.waiting().await;
    ljos_cli::retire_seat(ljos_cli::runner_pid());
    ended?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both transports configure `WORKER_STACK` on the Tokio builder.
    /// Probing `pthread_attr_getstack` inside a multi-test process flakes
    /// on glibc because NPTL's `stack_cache` recycles exited 2 MiB test
    /// stacks for 1 MiB requests (`size <= cached <= 4 * size`).
    #[test]
    fn a_listen_blocking_thread_uses_the_stdio_stack() {
        let _process = crate::process_lock();
        let want = format!("thread_stack_size: Some({WORKER_STACK})");
        let stdio_dbg = format!("{:?}", runtime_builder(false));
        let listen_dbg = format!("{:?}", runtime_builder(true));
        assert!(stdio_dbg.contains(&want), "stdio builder: {stdio_dbg}");
        assert!(listen_dbg.contains(&want), "listen builder: {listen_dbg}");
        let rt = runtime(true).expect("listen runtime");
        let ran = rt
            .block_on(async { tokio::task::spawn_blocking(|| 1usize).await })
            .expect("blocking task");
        assert_eq!(ran, 1);
    }
}
