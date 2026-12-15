The test that compares the README with the registry server name strips
the `\r` that ends a line before it compares.
Before, a README with Windows line endings failed it.
