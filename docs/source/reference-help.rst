:description: What the ljos help command prints, taken from this version.
:cover: https://leidarljos.github.io/ljos/_static/og.png

=========
Help text
=========


``ljos --help`` groups commands under Start, Daily, Tracker, Memory,
Coordination and Admin.
The first group is what a new seat needs.
A command a runner or git calls, and other rarely typed commands, stay
off that list.
They still run.
``ljos help --all`` lists every command.

.. BEGIN ljos-sample help

.. code:: text

   $ ljos --version
   ljos 1.4.0
   $ ljos --help
   Memory, a work tracker and a command guard for coding runners

   Usage: ljos <COMMAND>

   Start:
     doctor       Check that ljos is ready, and print the rows that need action [alias: status]

   Options:
     -h, --help     Print help
     -V, --version  Print version

   A seat is the name in `LJOS_SEAT`: the person or agent this process acts as. Start with `ljos doctor`, `ljos prefer "..."`, `ljos policy -- COMMAND` and `ljos onboard`. `ljos protocol` explains the rest. `ljos help --all` lists every command.
   $ ljos doctor --help
   Check that ljos is ready, and print the rows that need action.

   Exit 1 when a required program, the memory store or its token does not answer, the tool server a runner starts or the cloud signing key does not, the note queue is damaged, or the tracker directory is not writable. A tracker that has not been created yet does not fail this command.

   Offline by default (`--offline`): no network calls to crates.io are made, and fresh 24-hour day-cache entries under `$XDG_CACHE_HOME/ljos` are read locally. Pass `--check-crates` (alias `--do-cargo-check`) only interactively when you want to check published versions on `https://index.crates.io/`; do not pass it indiscriminately in scripts, loops, CI, or ephemeral hosts.

   `ljos status` runs this same check.

   For `LJOS_REGISTRY_CHECK`, `LJOS_PROBE_WAIT`, `LJOS_USER_RULES_SYNC_MS`, `LJOS_CLAIM_NOW`, and the single-default numeric settings this command checks, a value the reader does not keep ends with `; ignored, ... is in effect`.

   A value of those settings stopped at a ceiling ends with `; clamped to ...`.

   When an environment variable overrides `mcp.row_cap`, `mcp.idle_drop`, or `mcp.orphan_idle`, that file row ends with `; overridden by` that variable and the value in effect.

   Usage: ljos doctor [OPTIONS]

   Options:
         --all
             Print every row, the ones that answer included
             
             [alias: --verbose]

         --fix
             Refresh runner skills and runner env files this ljos wrote, and replace a stale cloud guard rule file. Also create a missing ljos home and config file, move a stale lock or pid file aside, start packsetd with `packset ensure`, and record a runner session seat. A skill edited by hand, an env file ljos did not write, a cloud guard file that is missing or not a known older version, git hooks, runner hooks, policy, credentials and keys are left in place. A stale file is moved aside with a `.bak` suffix

         --offline
             Skip live crates.io lookups (the default)

         --check-crates
             Query https://index.crates.io/ for published versions of seat crates (cached for 24h under $XDG_CACHE_HOME/ljos). Do not pass this in scripts, loops, CI, or ephemeral hosts
             
             [alias: --do-cargo-check]

         --capnp
             Write the report as a binary Cap'n Proto DoctorReport message on stdout

         --json
             Print the health report and habitat rows as JSON

     -h, --help
             Print help (see a summary with '-h')

   Example: `ljos doctor`

.. END ljos-sample help
