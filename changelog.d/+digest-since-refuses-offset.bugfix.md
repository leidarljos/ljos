`ljos digest --since` refuses a time with an offset and no seconds,
such as `2026-12-13T09:00-06:00`, which it read as 09:00:06 `UTC`.
It refuses an offset with no colon, such as `-0600`, which it dropped.
It refuses trailing text too.
A time with seconds and an offset such as `-06:00` still works.
