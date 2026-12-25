A shared `ljos-mcp --listen` answered nobody once 64 connections were
open, which some thirty windows reach.
It now takes 512, closes one that has been idle for two minutes, and
runs 32 calls at once in place of 8.
A stop took 35 seconds while a client held its event stream open, and
now ends that stream.
A read that names no seat waits for the writes of its own window, and
no longer for those of every other window.
