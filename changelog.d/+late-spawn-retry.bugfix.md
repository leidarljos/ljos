A tracker write whose child was still starting when its wait ran out
now retries under the same limits as one that stalled after it
started.
Before this, a `vissue note` with a slow start gave up at once.
