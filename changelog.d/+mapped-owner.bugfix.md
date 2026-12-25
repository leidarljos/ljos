In a container or user namespace that maps your user id, a tracker
commit keeps the owners in git's index as they are.
Before, git outside had to read every file of the tracker again on
each call.
