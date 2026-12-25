After an install, `ljos-mcp --listen` runs the new binary in its own
process at the first moment without a request.
The port stays open, and a service manager sees no restart.
The server also takes a socket passed by `LISTEN_FDS`, so a systemd
socket unit can hold the port.
