`ljos release` keeps the claim graph when the project file is present
and its parse returns an error.
Finish names the holder and leaves the sitting open.
A project file whose read fails from the start names that holder too,
in place of the store-not-writable line.
