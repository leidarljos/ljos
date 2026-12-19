A forked child no longer keeps a regular-file lock another thread
already released.
These children close inherited regular files before they wait or start
their program.
A tracker push closes them while it waits for its lock, and the
tracker's `git gc` closes them too.
The writer of a staged executable, `ljos hook --drain`, `ljos hookd`
and a user-rules git command close them as well.
The worker of `ljos hook --judge-worker` does the same.
So do a detached panel opener, a detached wake and a detached
`ljos hook --finish-session`.
A panel member and a tool command of `ljos-mcp --listen` close them
too.
The copy a hook starts when `LJOS_HOOK_TRACE` is set closes them as
well.
A tool command started without `ljos-mcp --listen`, and a detached
`ljos hud`, leave those files open.
For the children that close them, that lock now ends when its owner
closes it.
