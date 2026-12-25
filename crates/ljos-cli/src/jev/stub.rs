//! A local endpoint for the judge tests. It answers each request with the
//! next reply of a script, or with what a function says to it, and keeps
//! what it was sent.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;

/// One scripted reply.
pub(super) struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
    wait: Duration,
}

impl Reply {
    pub(super) fn status(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.to_string(),
            wait: Duration::ZERO,
        }
    }

    pub(super) fn json(body: Value) -> Self {
        Self::status(200, &body.to_string())
    }

    pub(super) fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// The same reply, held back for `wait`.
    pub(super) fn after(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }
}

/// One request as the endpoint saw it.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    /// The request line and the headers.
    pub head: String,
    pub body: Value,
}

pub(super) struct Stub {
    pub url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Stub {
    /// Answer one request per reply, in order, then close the port.
    pub(super) fn serve(script: impl IntoIterator<Item = Reply>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        let script: Vec<Reply> = script.into_iter().collect();
        std::thread::spawn(move || {
            for reply in script {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let Some(request) = take(&stream) else {
                    continue;
                };
                kept.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request);
                std::thread::sleep(reply.wait);
                give(&stream, &reply);
            }
        });
        Self { url, seen }
    }

    /// Answer every request with what `on` says to it, each on a thread of
    /// its own, so one that waits does not hold up another.
    pub(super) fn answering(on: impl Fn(&Seen) -> Reply + Send + Sync + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        let on = Arc::new(on);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (kept, on) = (Arc::clone(&kept), Arc::clone(&on));
                std::thread::spawn(move || {
                    let Some(request) = take(&stream) else {
                        return;
                    };
                    kept.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(request.clone());
                    let reply = on(&request);
                    std::thread::sleep(reply.wait);
                    give(&stream, &reply);
                });
            }
        });
        Self { url, seen }
    }

    pub(super) fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn take(stream: &std::net::TcpStream) -> Option<Seen> {
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line == "\r\n" {
            break;
        }
        head.push_str(&line);
    }
    let length: usize = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse().ok())?
        })
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Seen {
        head,
        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
    })
}

fn give(mut stream: &std::net::TcpStream, reply: &Reply) {
    let headers: String = reply
        .headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    let _ = write!(
        stream,
        "HTTP/1.1 {} Stub\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n{headers}\r\n{}",
        reply.status,
        reply.body.len(),
        reply.body
    );
}
