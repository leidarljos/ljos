`ljos sitting --verbose` prints the version each binary on `PATH` reports, and `ljos_sitting` returns that full string.
The short sitting's doctor section leaves an `ok` row out.
`ljos doctor` and `ljos_doctor` read `https://index.crates.io/` at most once per seat crate per day and keep the highest release whose line has `"yanked": false`.
`ljos doctor --verbose` prints that version on the row of each installed seat binary whose crate answered, and `--all` is that flag.
The request sends `ljos-doctor/<version> (+https://github.com/leidarljos/ljos)`.
The `crates.io` warn row is printed when every read missed, and a day-cache hit counts as a version.
A release core is three numeric parts with no leading zeroes, and `+` build metadata is dropped.
`curl` is started with `-f`, so an HTTP error is a miss.
