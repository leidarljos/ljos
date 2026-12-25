//! When `vissue create --help` lists `--encrypt`, the test enrolls a key,
//! `ljos file --encrypt` exits 0, and stdout is one non-empty line, the id.
//! The tracker gains one commit, `Software/demo/issues/<id>.sealed` is a
//! directory, the title is not on `Software/demo/issues.org`, and no file
//! the tracker holds contains the title bytes in the clear.
//! When that help does not list `--encrypt`, the command exits 1 with an
//! empty stdout and the refusal line on stderr, the commit count is
//! unchanged, and the title is not on `Software/demo/issues.org`.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use deed_world::{said, World};

/// The refusal line `ljos file --encrypt` prints when `vissue create --help`
/// lacks `--encrypt`, as vissue 0.25.0 does. The pinned release never prints it.
/// The line names no path and no version, so the whole line is the check.
const REFUSAL: &str = concat!(
    "vissue failed (exit 2): error: unexpected argument '--encrypt' found ",
    "tip: to pass '--encrypt' as a value, use '-- --encrypt' ",
    "Usage: vissue create --project <PROJECT> <TITLE> ",
    "For more information, try '--help'.\n",
);

/// When `vissue create --help` lists `--encrypt`, the test enrolls a key,
/// `ljos file --encrypt` exits 0, and stdout is one non-empty line, the id.
/// The tracker gains one commit, `Software/demo/issues/<id>.sealed` is a
/// directory, the title is not on `Software/demo/issues.org`, and no file
/// the tracker holds contains the title bytes in the clear.
/// When that help does not list `--encrypt`, the command exits 1 with an
/// empty stdout and the refusal line on stderr, the commit count is
/// unchanged, and the title is not on `Software/demo/issues.org`.
#[test]
fn an_encrypted_filing_never_leaves_its_title_on_the_plain_board() {
    let world = World::with_vissue_on_path();
    let lists_encrypt = create_help_lists_encrypt(&world);
    if lists_encrypt {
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
    if lists_encrypt {
        assert_eq!(filed.status.code(), Some(0), "{}", said(&filed));
        assert!(!org.contains(title), "{org}\n{}", said(&filed));
        let stdout = String::from_utf8_lossy(&filed.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 1, "{}", said(&filed));
        let id = lines[0];
        assert!(!id.is_empty(), "{}", said(&filed));
        assert_eq!(world.commits(), before + 1, "{}", said(&filed));
        let sealed = world
            .tracker()
            .join("Software/demo/issues")
            .join(format!("{id}.sealed"));
        assert!(sealed.is_dir(), "{}\n{}", sealed.display(), said(&filed));
        let title_bytes = title.as_bytes();
        for (path, bytes) in world.tracker_files() {
            let clear = bytes
                .windows(title_bytes.len())
                .any(|window| window == title_bytes);
            assert!(
                !clear,
                "{} holds the title in the clear\n{}",
                path.display(),
                said(&filed)
            );
        }
    } else {
        assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
        assert!(filed.stdout.is_empty(), "{}", said(&filed));
        let err = String::from_utf8_lossy(&filed.stderr);
        assert_eq!(err.as_ref(), REFUSAL, "{}", said(&filed));
        assert_eq!(world.commits(), before, "{}", said(&filed));
        assert!(!org.contains(title), "{org}\n{}", said(&filed));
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
