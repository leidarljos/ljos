The `memory export` entries and the `LJOS_EXPORT_WAIT` environment rows say a value that is not a whole number of seconds, or is above 18446744073709551615, gives the 10 s default.
They also say whitespace around the number and one leading `+` are ignored, so `+7` gives 7 s.
