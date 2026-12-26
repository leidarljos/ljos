The crates.io stand-in in the doctor tests reads every URL a curl call
names and refuses a call that does not start with `-q` or `--disable`,
or that passes a config file.
