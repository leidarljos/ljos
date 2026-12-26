Row-file compaction and the book-queue drain lock now unlock their
open file descriptions before closing the descriptor.
A child forked while either lock is held no longer keeps it after the
holder drops the file, so the next cut or drainer can take the lock.
