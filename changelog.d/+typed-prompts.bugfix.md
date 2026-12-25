One session can type a prompt into the window of another, with
`herdr agent prompt` or `tmux send-keys`.
The seat kept such a prompt as the person's words, and a rule in it as
the person's preference.
The hook of the session that types now keeps a hash of the text.
The hook in the other window names that seat to its agent, and stores
nothing from the prompt as the person's.
Run `ljos onboard` once: the hooks then also see the MCP tools that
type into a window.
