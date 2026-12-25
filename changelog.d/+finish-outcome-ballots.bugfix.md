`ljos finish ID --outcome X` keeps the hand-back when the ballot list
does not read as a list.
It prints the `ljos learn ID --outcome X` command that retries and
exits 0.
In 1.4.0 the command returned an error after the tracker had saved the
hand-back, so a script took a finished sitting for a failed one.
