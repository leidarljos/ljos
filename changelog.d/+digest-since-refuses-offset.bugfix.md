`ljos digest --since` refuses a time with an offset and no seconds,
such as `2026-12-13T09:00-06:00`, which it read as 09:00:06 `UTC`.
It refuses trailing text too.
A time with seconds and an offset still works.
