A tool call's wait now counts the time its child takes to start.
On a loaded macOS runner one child took about 4 s to start, and a call
with a 400 ms wait came back that late.
A child still starting when the wait runs out is stopped before it
runs the tool, or killed.
A killed `vissue note` or `vissue claim` is read back from the ticket,
as after any other stall, so one that was saved is not reported as
lost.
