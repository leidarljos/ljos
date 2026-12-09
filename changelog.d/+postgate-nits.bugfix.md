The export miss line rounds a millisecond limit up, so a limit above zero and under 1 ms prints as `1 ms`.
When an earlier command deadline ends sooner than `LJOS_EXPORT_WAIT`, the command reference gives that limit as `in N s` for whole seconds and `in N ms` otherwise.
