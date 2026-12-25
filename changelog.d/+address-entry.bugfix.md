An entry that names a shared server by its address now counts as the
seat's own server.
The hook checked each call to such a server a second time.
`ljos onboard` added `env_vars` to such an entry in Codex's
`config.toml`, and Codex then refused to load the file.
`ljos doctor` asks each address once, and says when no server answers
there.
