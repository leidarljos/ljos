The workspace links `packset-core` 0.19.3 only.
`packset-client` 0.19.3 already pulled that crate.
The direct pin was still 0.18.1.
`Cargo.lock` held both, so the recall check failed.
