A tracker write no longer waits behind a writer that was killed and
never collected.
A server that runs for hours, such as `ljos-mcp --listen`, stops a
tool at its deadline.
A tool that took more than 200 ms to end stayed a zombie for as long
as the server ran.
Its process ID still answered a signal, so the tracker's pack lock
read as held, and no seat's change was committed or pushed until the
server stopped.
The server now collects the tool when it ends, and a lock that names a
zombie counts as left behind.
