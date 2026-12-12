Three claim paths now give `vissue claim` up to 4 s, not 2 s.
They are the sitting's claim, the claim `ljos note` or `ljos finish` retries, and the tracker write after a quiet claim graph.
A claim queued behind another writer's tracker commit then reaches the ticket instead of going claim-pending.
