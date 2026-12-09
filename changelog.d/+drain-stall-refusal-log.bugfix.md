`drain_tracker_pushes` now writes a `tracker-push-*.log` when its push of the queued tracker commits stalls, so `ljos doctor` names the stall for the commits that stay queued.
The persist follow-up that stops on a stall writes that log too.
