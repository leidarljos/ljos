//! The finish tool exposes evidence-gated close (`close: true`), and the workflow loop never claims it closes itself.

#[test]
fn the_loop_does_not_say_it_closes_itself() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    assert!(
        !src.contains("The loop closes itself"),
        "the workflow note still says the loop closes itself"
    );
}

#[test]
fn the_mcp_finish_tool_exposes_evidence_gated_close() {
    let src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/bin/ljos-mcp/server.rs"
    ))
    .unwrap();
    assert!(src.contains("pub close: bool"));
    assert!(!src.contains("ljos_finish does not close a ticket"));
    assert!(!src.contains("owner's grant"));
    assert!(!src.contains("again, A round"));
    assert!(src.contains(
        "A recorded signoff step stays TODO until its checks pass. Pass `close: true` (or run `ljos finish ID --close`) to close a non-checklist ticket after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets `double_check`. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close."
    ));
}
