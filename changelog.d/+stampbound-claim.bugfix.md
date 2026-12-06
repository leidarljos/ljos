A timed-out `vissue claim` is read back before it is run again, so a claim the stopped child already wrote is kept and `ljos finish` does not add a second `Claimed by` line.
