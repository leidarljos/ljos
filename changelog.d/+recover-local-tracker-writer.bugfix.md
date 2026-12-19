On Linux, a tracker writer can recover an interrupted local
transaction when the recorded lock, boot and PID namespace all match
and its process has exited.
Each write waits in the durable queue until the log and path index
cover it.
