//! A runner's `ljos` entry that names a server by its address.
//!
//! `ljos-mcp --listen` serves every window of a machine from one process.
//! The entry of a runner that reaches it has an address and no `command`:
//! the runner starts nothing, and the server has an environment of its own.

use std::time::Duration;

use serde_json::Value;

/// The keys runners read the address from.
const ADDRESS_KEYS: [&str; 3] = ["url", "httpUrl", "serverUrl"];

/// What the server calls itself when a request brings no token.
const CHALLENGE: &str = "realm=\"ljos-mcp\"";

/// How long [`ask`] waits. A server on this machine answers in a
/// millisecond, and one that hangs must not hold up a sitting.
const ASK_WAIT: Duration = Duration::from_secs(2);

/// Whether an entry under `key` that names an address is the seat's. An
/// address does not say which program answers it, so the name does: `ljos` is
/// what `ljos onboard` and the guides call the server.
#[must_use]
pub(crate) fn names_seat(key: &str) -> bool {
    key == "ljos"
}

/// The address in a JSON entry that names no command.
#[must_use]
pub(crate) fn in_json(entry: &Value) -> Option<String> {
    address(|key| entry.get(key).and_then(Value::as_str))
}

/// The address in a TOML entry that names no command.
#[must_use]
pub(crate) fn in_toml(entry: &toml::Value) -> Option<String> {
    address(|key| entry.get(key).and_then(toml::Value::as_str))
}

/// The address in the `[mcp_servers.ljos]` table of a `config.toml`.
#[must_use]
pub(crate) fn in_config_toml(text: &str) -> Option<String> {
    let table = text.parse::<toml::Table>().ok()?;
    in_toml(table.get("mcp_servers")?.get("ljos")?)
}

fn address<'a>(given: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    let text = |key| given(key).map(str::trim).filter(|value| !value.is_empty());
    if text("command").is_some() {
        return None;
    }
    ADDRESS_KEYS.into_iter().find_map(text).map(str::to_string)
}

/// What answered at an address.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// An `ljos-mcp`.
    Seat,
    /// Another program, or a proxy that answers first, with this status.
    Other(u16),
    /// No program, for this reason.
    Nothing(String),
    /// The address holds a variable only the runner expands.
    Unread,
}

/// Ask the server at `url` who it is. The request carries no token, and
/// `ljos-mcp` names itself when it asks for one.
#[must_use]
pub(crate) fn ask(url: &str) -> Answer {
    if url.contains(['$', '{']) {
        return Answer::Unread;
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(ASK_WAIT)
        .redirects(0)
        .build();
    let reply = match agent.get(url).call() {
        Ok(reply) | Err(ureq::Error::Status(_, reply)) => reply,
        Err(ureq::Error::Transport(broken)) => return Answer::Nothing(broken.kind().to_string()),
    };
    let named = reply
        .header("WWW-Authenticate")
        .is_some_and(|challenge| challenge.contains(CHALLENGE));
    if named {
        Answer::Seat
    } else {
        Answer::Other(reply.status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};

    /// Answer one request with `reply` and return the address and what was
    /// asked.
    fn one_answer(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", socket.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = socket.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
                request.push(byte[0]);
            }
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8(request).unwrap()
        });
        (url, asked)
    }

    #[test]
    fn a_server_that_asks_for_a_token_names_itself() {
        let _env_read = crate::test_env_read_lock();
        let (url, asked) = one_answer(
            "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer realm=\"ljos-mcp\"\r\nContent-Length: 0\r\n\r\n",
        );
        assert_eq!(ask(&url), Answer::Seat);
        let asked = asked.join().unwrap().to_ascii_lowercase();
        assert!(asked.starts_with("get /mcp "), "{asked}");
        assert!(!asked.contains("authorization:"), "{asked}");
    }

    #[test]
    fn another_program_at_the_address_is_not_the_seat() {
        let _env_read = crate::test_env_read_lock();
        let (url, asked) = one_answer("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(ask(&url), Answer::Other(404));
        asked.join().unwrap();
    }

    #[test]
    fn a_closed_port_says_so_and_a_variable_is_not_asked() {
        let _env_read = crate::test_env_read_lock();
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", socket.local_addr().unwrap());
        drop(socket);
        assert!(matches!(ask(&url), Answer::Nothing(_)), "{url}");
        assert_eq!(ask("${LJOS_MCP}/mcp"), Answer::Unread);
    }

    #[test]
    fn each_key_a_runner_reads_the_address_from_is_known() {
        let _env_read = crate::test_env_read_lock();
        for key in ADDRESS_KEYS {
            let entry = serde_json::json!({ key: " http://127.0.0.1:8762/mcp " });
            assert_eq!(
                in_json(&entry).as_deref(),
                Some("http://127.0.0.1:8762/mcp"),
                "{key}"
            );
        }
        for entry in [
            serde_json::json!({"command": "ljos-mcp", "url": "http://127.0.0.1:8762/mcp"}),
            serde_json::json!({"url": "  "}),
            serde_json::json!("http://127.0.0.1:8762/mcp"),
        ] {
            assert_eq!(in_json(&entry), None, "{entry}");
        }
    }
}
