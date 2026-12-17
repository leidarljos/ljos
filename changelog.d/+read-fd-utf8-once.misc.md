The second UTF-8 check in `read_fd_to_string`, after the bytes were
cut at the last whole character, is gone.
A board that ends inside a character still reads up to it.
A byte that is not UTF-8 anywhere else still fails the read.
