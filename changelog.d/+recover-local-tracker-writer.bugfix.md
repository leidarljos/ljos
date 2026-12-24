On Linux, a tracker writer can recover a local transaction interrupted
while loading the pack or writing to it.
Recovery requires a matching lock, boot and PID namespace and a
process that has exited.
The writer preserves malformed or conflicting checkpoint locks.
Each write waits in the durable queue until the log and path index
cover it.
