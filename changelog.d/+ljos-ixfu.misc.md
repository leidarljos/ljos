`hashFiles` in the macOS MCP sibling cache key covers `.github/sibling-pin` and `scripts/mcp-sibling-pins.sh`.
`runner.os` and `runner.arch` are joined into that key with `sibling-bin-` and the hash.
A restored binary is kept when `--version` exits 0 and the first line is the pin.
A cache miss saves under the primary key.
After an exact hit of the base key that rebuilt a row, the run saves under the base key plus `-rebuilt` when that repaired key was absent.
An exact hit of the repaired key never saves.
