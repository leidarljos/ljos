A lock wait under an MCP tool call marks the call failed only when its own time bound is spent, so a sitting whose lock wait runs out still returns the sitting.
A tracker write under a sitting's wall that runs out of time returns to the caller, so the sitting still records its local claim.
