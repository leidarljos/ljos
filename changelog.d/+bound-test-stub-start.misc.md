Two tests that spend a tool bound during a child wait now wait for
their stub to start.
On a slow macOS runner the stub had not started within 400 ms, so the
bound never ran out and the test failed.
