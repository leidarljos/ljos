Tracker writes reuse log tiles within one pack lock.
Appending a note to a path with a long history reads each cached bundle
once, even when many index entries refer to it.
