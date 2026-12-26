The working directory probe parks only in a private directory it just
made under a trusted temporary directory, held by descriptor.
An open temporary directory, or a name that already exists, is not
entered, and the process stays in the start directory.
