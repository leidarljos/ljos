Since 1.2.1, the reference names the default of
`LJOS_MESH_SHIELDS_UP`.
It does the same for `LJOS_MESH_SOCKET` and `LJOS_MESH_SOCKS_PORT`.
`mesh up` reads the shields and socks values, and `mesh status` reads
the socket.
The `LJOS_MESH_SOCKET` default names the socket file
`leidarljos-mesh/tailscaled.sock` and the mesh state socket it falls
back to.
The `LJOS_MESH_SOCKS_PORT` default names a trimmed port above 0, then
a positive `ports.socks`, then `1055`.
The rst environment reference lists `LJOS_CALL_TIMEOUT`.
The `--socks-port` help says that `0`, like an omitted flag, falls
through to the next source.
