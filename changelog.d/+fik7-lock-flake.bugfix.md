A forked child no longer keeps a regular-file lock another thread
already released.
The child closes inherited regular files before it waits or execs.
That lock now ends when its owner closes it.
