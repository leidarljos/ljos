`ljos prefer --user --sync` and automatic user-rule sync no longer
pass `-c core.hooksPath=/dev/null` to `git`, so hosts with a git shim
or shared hooks path can exchange user rules without being refused.
