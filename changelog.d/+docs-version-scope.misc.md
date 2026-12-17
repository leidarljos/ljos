The docs version check reads the cached column only after `crates.io`,
and the bump keeps a `v` before a version.
The doctor and help blocks that `gen_samples.py` writes now come from
`scripts/ljos_version.py`.
