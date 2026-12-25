Past 32 MiB of loose objects, `ljos finish` and `ljos sync` packed the
whole tracker again.
In a tracker of a few gigabytes that wrote all of them for each 32 MiB
of notes, and held up every write for minutes.
They now pack the loose objects alone and leave a large pack as it is.
A full `git gc` still runs once a week, to delete old unreachable
objects.
