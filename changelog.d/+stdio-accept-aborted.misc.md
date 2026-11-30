The stdio fault listener continues after `accept` returns `ECONNABORTED`.
Rust reports that errno as `ErrorKind::ConnectionAborted`, and the loop stays open for the next connection.
