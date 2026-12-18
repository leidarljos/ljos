`ljos digest --since` refuses a date or time with a space in place of
a leading zero, such as `2026-12- 3`, which it read as the third.
It refuses a leap second such as `2026-12-13T09:00:60` too, where it
used to take 09:00:59.
