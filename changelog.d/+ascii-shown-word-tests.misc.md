Tests now check that a typed word or id with a letter or digit outside
ASCII is never named back.
`ljos search --café` and a flag with a Cyrillic letter print `<flag>`.
