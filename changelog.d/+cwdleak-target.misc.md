The cwd probe uses `HOME/.cache/ljos-cwdleak-guard` when the cargo target directory sits in a temp root, `HOME` is set, and that cache sits outside the temp roots.
The cargo target directory is a non-empty runtime `CARGO_TARGET_DIR`, then a non-empty compile-time `option_env!("CARGO_TARGET_DIR")`, otherwise `CARGO_MANIFEST_DIR` joined with `../../target`.
`--target-dir`, `build.target-dir`, and `CARGO_BUILD_TARGET_DIR` are not read.
The probe keeps the cargo target path when `HOME` is unset or that cache sits in a temp root.
The guard assert then panics when the kept path sits in a temp root.
