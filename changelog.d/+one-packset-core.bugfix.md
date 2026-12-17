The workspace links `packset-core` 0.19.3 only.
`packset-client` 0.19.3 already pulled that crate, and the direct pin
was still 0.18.1, so `Cargo.lock` held both and the recall check failed.
