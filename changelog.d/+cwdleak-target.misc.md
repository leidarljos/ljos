The cwd probe uses `HOME/.cache/ljos-cwdleak-guard` when the cargo target directory sits in a temp root, `HOME` is set, and that cache sits outside the temp roots.
`cargo_target_dir` takes any non-empty runtime `CARGO_TARGET_DIR` before `option_env!("CARGO_TARGET_DIR")`. An absolute runtime value is that stored path. A relative runtime value is the layout root of this executable when that root is present. The compiled value counts only when the runtime value is empty: an absolute compiled value is that stored path, and a relative compiled value is that layout root when it is present.
That layout root is the parent of `<profile>` on this executable (`<target-dir>/[<triple>/]<profile>/deps/<bin>`, or `<target-dir>/[<triple>/]<profile>/<bin>` when cargo linked the binary out of `deps`).
A host build yields `<target-dir>`. A `--target` build yields `<target-dir>/<triple>`, the root of that build.
A relative `CARGO_TARGET_DIR`, and an empty pair, name that layout root when it is present. Cargo chooses `<target-dir>` with `--target-dir`, then `CARGO_TARGET_DIR` joined to the `cargo` process cwd, then `build.target-dir`, then the default `<workspace root>/target` when all three are unset. `CARGO_BUILD_TARGET_DIR` sets the `build.target-dir` key.
`cargo -C` (nightly, `-Z unstable-options`) changes the `cargo` cwd before `--target-dir` is joined.
An absolute runtime `CARGO_TARGET_DIR` stays the stored path when `--target-dir` names another directory.
When `current_exe` fails or `exe_layout_root` finds no root, the stored path is kept, and an empty pair stays `CARGO_MANIFEST_DIR` joined with `../../target`.
The probe keeps the cargo target path when `HOME` is unset or that cache sits in a temp root.
The guard assert then panics when the kept path sits in a temp root.
