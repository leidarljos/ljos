The cwd probe uses `HOME/.cache/ljos-cwdleak-guard` when the cargo target directory sits in a temp root, `HOME` is set, and that cache sits outside the temp roots.
The probe keeps the cargo target path when `HOME` is unset or that cache sits in a temp root.
The guard assert then panics when the kept path sits in a temp root.
