//! On the pin, vissue refuses `--encrypt`.
//!
//! The command exits 1, stdout is empty, and stderr is the refusal line.
//! The tracker gets no commit. The title is not on
//! `Software/demo/issues.org`.
//! When `vissue create --help` lists `--encrypt`, the test enrolls a key
//! and the new id is a directory ending in `.sealed`.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use deed_world::{said, World};

/// The refusal line `ljos file --encrypt` prints on the pinned vissue.
/// The line names no path and no version, so the whole line is the check.
const REFUSAL: &str = concat!(
    "vissue failed (exit 2): error: unexpected argument '--encrypt' found ",
    "tip: to pass '--encrypt' as a value, use '-- --encrypt' ",
    "Usage: vissue create --project <PROJECT> <TITLE> ",
    "For more information, try '--help'.\n",
);

/// On the pin, vissue refuses `--encrypt`.
///
/// The command exits 1, stdout is empty, and stderr is the refusal line.
/// The tracker gets no commit. The title is not on
/// `Software/demo/issues.org`.
/// When `vissue create --help` lists `--encrypt`, the test enrolls a key
/// and the new id is a directory ending in `.sealed`.
#[test]
fn an_encrypted_filing_never_leaves_its_title_on_the_plain_board() {
    let world = World::with_vissue_on_path();
    if create_help_lists_encrypt(&world) {
        let enrolled = world
            .command("vissue")
            .args(["secret", "keygen", "--enroll"])
            .output()
            .unwrap();
        assert!(enrolled.status.success(), "{}", said(&enrolled));
    }
    let before = world.commits();
    let title = "Rotate the signing keys";
    let filed = world.ljos(&["file", "--encrypt", "-p", "demo", "--top", title]);
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(!org.contains(title), "{org}\n{}", said(&filed));
    if !filed.status.success() {
        assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
        assert!(filed.stdout.is_empty(), "{}", said(&filed));
        let err = String::from_utf8_lossy(&filed.stderr);
        assert_eq!(err.as_ref(), REFUSAL, "{}", said(&filed));
        assert_eq!(world.commits(), before, "{}", said(&filed));
    } else {
        let stdout = String::from_utf8_lossy(&filed.stdout);
        let id = stdout.lines().next().unwrap_or("").trim();
        assert!(!id.is_empty(), "{}", said(&filed));
        let sealed = world
            .tracker()
            .join("Software/demo/issues")
            .join(format!("{id}.sealed"));
        assert!(sealed.is_dir(), "{}\n{}", sealed.display(), said(&filed));
    }
}

fn create_help_lists_encrypt(world: &World) -> bool {
    let help = world
        .command("vissue")
        .args(["create", "--help"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&help.stdout),
        String::from_utf8_lossy(&help.stderr)
    );
    text.split_whitespace().any(|word| word == "--encrypt")
}
