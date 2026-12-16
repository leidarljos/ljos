The first-run tests now give each seat its own pack port.
Two seats in one test run could get the same port and then fail on
each other's writer.
