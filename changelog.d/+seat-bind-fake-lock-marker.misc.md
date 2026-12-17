`the_fake_vissue_waits_for_the_issues_lock` waits for a marker file.
The fake creates it when it finds the lock held.
The fake quotes a board path with a single quote in it.
The test retries `flock` when a signal interrupts it.
