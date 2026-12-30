`ljos release` and `ljos finish` keep the claim graph when the issues
lock fails to open.
A lock that breaks after the release puts the claim back, and finish
keeps the sitting open.
A stale day count leaves that kept claim out of the TODO line.
