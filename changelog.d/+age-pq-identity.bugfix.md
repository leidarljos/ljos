`AGE-SECRET-KEY-PQ-1` identities, the post-quantum keys that
`age-keygen` writes by default from age 1.4.0, now count as age
identities.
`ljos cloud up` refused such a key.
A `cloud.age` that held one was left out when a scope cloud log was
opened, so that log stayed unread.
