The live git stall drain test now commits the tracker attributes
itself before the stall.
It no longer depends on that commit finishing inside a 1 s budget on a
slow runner.
