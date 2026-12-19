The reference names the default of `LJOS_MESH_SHIELDS_UP`.
It does the same for `LJOS_MESH_SOCKET` and `LJOS_MESH_SOCKS_PORT`.
`mesh up` reads the shields and socks values, and `mesh status` reads
the socket.
The `LJOS_MESH_SOCKET` default names the socket file
`leidarljos-mesh/tailscaled.sock` and the mesh state socket it falls
back to.
The `LJOS_MESH_SOCKS_PORT` default names a positive `ports.socks`.
The rst environment reference lists `LJOS_CALL_TIMEOUT`.
The `--socks-port` help names a positive port.
