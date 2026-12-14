When the claim graph is quiet, the `ljos sitting` line says the claim is saved in the tracker and the `ljos finish` line says the finish is saved.
Both lines say there is nothing to run again.
The finish line used to say the claim was still in the tracker.
Now it appears only when the tracker wrote the release or the close.
A `show` that stays quiet through its retries says nothing was written, so run it again.
For a `note` that stays quiet through its retries, the line says the note may not be saved, so check `ljos show ID` and run the note again if it is missing.
Any other tracker verb that stays quiet through its retries says the id may not have changed, so check `ljos show ID` before you run it again.
When the claim graph gives no list, `ljos release --stale` says no claim was handed back and to run it again.
