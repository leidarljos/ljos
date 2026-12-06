`ljos mesh acl` reads the policy fields in `mesh.toml`.
`ljos mesh up` takes `ports.socks` and `shields_up` from a `mesh.toml` with every required field, no unknown field, and a swarm id of 1 to 53 lowercase letters, digits and inner dashes, and only when no flag or environment variable supplies that field.
A `mesh.toml` that `ljos mesh acl` cannot read leaves `up` on its built-in default for a field that no flag or environment variable supplies.
`ljos mesh down` reads nothing in that file.
`up` ignores `login_server`, `key_env`, `swarm` and the four box ports.
The join key is `--key-file` or `LJOS_MESH_KEY_FILE`.
The login server is `--login-server` or `LJOS_MESH_LOGIN_SERVER`, or `https://hs.grund.rgoswami.me` when both are unset.
The hostname is `--hostname`, or the system hostname.
When `--socks-port` is omitted or `0`, a zero or unparseable `LJOS_MESH_SOCKS_PORT`, after surrounding whitespace is removed, falls through to the file, and a padded positive port is kept.
When `--shields-up` is omitted, `LJOS_MESH_SHIELDS_UP` is true only for `1`, `true`, `yes` and `on` after trimming and lowercasing.
Any other non-empty value means false and leaves the file unread.
A value that is blank after trimming falls through to the file.
A missing `mesh.toml` names the policy read and those two defaults.
