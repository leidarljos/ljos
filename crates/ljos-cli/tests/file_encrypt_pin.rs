//! An encrypted filing must not leave its title on the plain board.
//!
//! The test holds on the pin, where vissue refuses `--encrypt`, and on a
//! vissue that takes the flag.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use deed_world::{said, World};

/// The title stays off `Software/demo/issues.org`.
///
/// On the pinned vissue the command is refused and the tracker is unchanged.
/// On a vissue that takes `--encrypt` the ticket is stored under `.sealed`.
/// The test holds on the pin, where vissue refuses, and on a vissue that
/// takes the flag.
#[test]
fn an_encrypted_filing_never_leaves_its_title_on_the_plain_board() {
    let world = World::new();
    let before = world.commits();
    let title = "Rotate the signing keys";
    let filed = world.ljos(&["file", "--encrypt", "-p", "demo", "--top", title]);
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(!org.contains(title), "{org}\n{}", said(&filed));
    if !filed.status.success() {
        assert_eq!(world.commits(), before, "{}", said(&filed));
        assert!(
            !filed.stdout.is_empty() || !filed.stderr.is_empty(),
            "{}",
            said(&filed)
        );
    }
}
