`buffered_response` waits up to 2s for the loopback client to become readable and reads until EOF.
The reply carries `Connection: close`, and the server stream is dropped after the write.
