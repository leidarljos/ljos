`ljos mesh pull` now skips a lane file or a lane tag with a newline, a
tab or another control character, as `ljos mesh push` refuses such a
lane.
A control character in the C1 range, such as U+0085, counts too.
