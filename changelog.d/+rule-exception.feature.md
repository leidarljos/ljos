A rule pattern can name an exception:
`*ssh*cluster*make* unless *srun*` warns on a build in a login shell
and leaves out one that goes through the queue.
