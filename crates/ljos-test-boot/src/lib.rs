//! Move a test process out of a host runner cgroup, and drop runner
//! variables, before `main`. The object is linked only into crates that
//! name this one. `ljos` does not.
//!
//! [`Packsetd`] starts the pack writer for a test and stops it again.
//!
//! [`git`] and [`fresh_dir`] are the git and the scratch directories a
//! test uses.

mod closed_port;
mod packsetd;
mod scratch;

pub use closed_port::ClosedPort;
pub use packsetd::{reap_listener, Builder, Packsetd};
pub use scratch::{
    build_target, checkout, checkout_seats, fresh_dir, git, git_at, git_ceiling, home_seats,
    no_login_git_config, GIT_CEILING,
};

use std::ffi::c_char;

static PROCESS_STATE: std::sync::RwLock<()> = std::sync::RwLock::new(());
type ReadLock = std::sync::RwLockReadGuard<'static, ()>;
type ReadSlot = std::cell::RefCell<Option<ReadLock>>;
type ReadHandle = std::rc::Rc<ReadSlot>;
type WeakReadHandle = std::rc::Weak<ReadSlot>;

/// Shared access to process-global state for a test that only reads it.
#[must_use = "hold the guard for every process-global read"]
pub struct EnvReadGuard {
    held: ReadHandle,
}

/// Exclusive access to process-global state for a test that changes it.
#[must_use = "hold the guard until process-global state is restored"]
pub struct EnvWriteGuard {
    held: Option<std::sync::RwLockWriteGuard<'static, ()>>,
    restore: Option<WeakReadHandle>,
}

thread_local! {
    static TEST_READER: std::cell::RefCell<Option<WeakReadHandle>> =
        const { std::cell::RefCell::new(None) };
}

/// Hold process environment, current directory and other process-global
/// paths still while a test reads them.
pub fn env_read_lock() -> EnvReadGuard {
    let held = std::rc::Rc::new(std::cell::RefCell::new(Some(
        PROCESS_STATE
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )));
    TEST_READER.with(|slot| *slot.borrow_mut() = Some(std::rc::Rc::downgrade(&held)));
    EnvReadGuard { held }
}

/// Exclude every process-global reader while a test changes process state.
pub fn env_write_lock() -> EnvWriteGuard {
    let restore = TEST_READER.with(|slot| slot.borrow().clone());
    if let Some(held) = restore.as_ref().and_then(std::rc::Weak::upgrade) {
        drop(held.borrow_mut().take());
    }
    EnvWriteGuard {
        held: Some(
            PROCESS_STATE
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ),
        restore,
    }
}

impl Drop for EnvReadGuard {
    fn drop(&mut self) {
        TEST_READER.with(|slot| {
            let ours = slot
                .borrow()
                .as_ref()
                .and_then(std::rc::Weak::upgrade)
                .is_some_and(|held| std::rc::Rc::ptr_eq(&held, &self.held));
            if ours {
                slot.borrow_mut().take();
            }
        });
    }
}

impl Drop for EnvWriteGuard {
    fn drop(&mut self) {
        drop(self.held.take());
        if let Some(held) = self.restore.as_ref().and_then(std::rc::Weak::upgrade) {
            *held.borrow_mut() = Some(
                PROCESS_STATE
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        }
    }
}

/// An exclusive test environment restored before another test can enter.
#[must_use = "dropping the guard restores the environment and cwd"]
pub struct TestEnv {
    _guard: EnvWriteGuard,
    vars: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    cwd: Option<std::path::PathBuf>,
}

/// Snapshot and exclusively hold the process environment and current
/// directory. Integration tests use this instead of file-local mutexes.
pub fn env_lock() -> TestEnv {
    let guard = env_write_lock();
    let vars = std::env::vars_os().collect();
    let cwd = std::env::current_dir().ok();
    TestEnv {
        _guard: guard,
        vars,
        cwd,
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let keep: std::collections::HashSet<_> =
            self.vars.iter().map(|(key, _)| key.clone()).collect();
        for (key, value) in &self.vars {
            // SAFETY: TestEnv holds the process-global writer lock.
            unsafe { std::env::set_var(key, value) };
        }
        let added: Vec<_> = std::env::vars_os()
            .map(|(key, _)| key)
            .filter(|key| !keep.contains(key))
            .collect();
        for key in added {
            // SAFETY: TestEnv holds the process-global writer lock.
            unsafe { std::env::remove_var(key) };
        }
        if let Some(cwd) = &self.cwd {
            let _ = std::env::set_current_dir(cwd);
        }
    }
}

#[cfg(target_os = "linux")]
extern "C" {
    pub fn ljos_test_enter_cgroup(dir: *const c_char) -> i32;
    pub fn ljos_test_session_cgroup();
}

#[cfg(not(target_os = "linux"))]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn ljos_test_enter_cgroup(_dir: *const c_char) -> i32 {
    -1
}

#[cfg(not(target_os = "linux"))]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn ljos_test_session_cgroup() {}

/// Address of the mover. A test binary keeps a pointer to it so the
/// linker pulls the object, constructor included.
#[doc(hidden)]
pub const ENTER: unsafe extern "C" fn(*const c_char) -> i32 = ljos_test_enter_cgroup;

/// Address of the load-time setup. Referencing it keeps that function.
#[doc(hidden)]
pub const SESSION: unsafe extern "C" fn() = ljos_test_session_cgroup;

/// The payload of one HTTP response.
///
/// packsetd 0.17.9 and later stream a listing with chunked transfer
/// encoding. The bytes after the header are then a chunk size, the JSON,
/// and a closing zero. A reader that parses those bytes as JSON stops on
/// the size. A response with a content length is the body as written.
///
/// # Errors
///
/// The text has no header, a chunk size is not hex, or a chunk is short.
pub fn http_body(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(format!("no http body: {raw}"));
    };
    let head = &raw[..at];
    let mut rest = &bytes[at + 4..];
    let chunked = head.lines().any(|line| {
        let Some((name, value)) = line.split_once(':') else {
            return false;
        };
        name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
    });
    if !chunked {
        return String::from_utf8(rest.to_vec()).map_err(|err| err.to_string());
    }
    let mut out = Vec::new();
    loop {
        let Some(split) = rest.windows(2).position(|w| w == b"\r\n") else {
            return Err(format!("short chunk: {raw}"));
        };
        let size_line = std::str::from_utf8(&rest[..split]).map_err(|err| err.to_string())?;
        let size_token = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_token, 16)
            .map_err(|err| format!("chunk size {size_line:?}: {err}"))?;
        rest = &rest[split + 2..];
        if size == 0 {
            break;
        }
        if rest.len() < size + 2 {
            return Err(format!("truncated chunk of {size}"));
        }
        out.extend_from_slice(&rest[..size]);
        if &rest[size..size + 2] != b"\r\n" {
            return Err("chunk missing CRLF".to_string());
        }
        rest = &rest[size + 2..];
    }
    String::from_utf8(out).map_err(|err| err.to_string())
}

/// Move this process into `dir`.
///
/// # Errors
///
/// The directory cannot be created, or the kernel rejects the process
/// write. `errno` from that write is returned.
pub fn enter(dir: &str) -> std::io::Result<()> {
    let path = std::ffi::CString::new(dir).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "cgroup path contains a nul",
        )
    })?;
    // SAFETY: `path` is a NUL-terminated string. The mover only reads it
    // for the duration of the call.
    let rc = unsafe { ljos_test_enter_cgroup(path.as_ptr()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Pull the test object into this binary. Invoke once at crate root.
#[macro_export]
macro_rules! harness {
    () => {
        #[used]
        #[allow(dead_code)]
        static LJOS_TEST_HARNESS: unsafe extern "C" fn(*const std::ffi::c_char) -> i32 =
            $crate::ENTER;
        #[used]
        #[allow(dead_code)]
        static LJOS_TEST_SESSION: unsafe extern "C" fn() = $crate::SESSION;
        #[used]
        #[allow(dead_code)]
        static LJOS_TEST_CANON: unsafe extern "C" fn() = $crate::CANON_TMP;
    };
}

#[cfg(test)]
#[used]
#[allow(dead_code)]
static LJOS_TEST_HARNESS: unsafe extern "C" fn(*const c_char) -> i32 = ENTER;

#[cfg(test)]
#[used]
#[allow(dead_code)]
static LJOS_TEST_SESSION: unsafe extern "C" fn() = SESSION;

extern "C" {
    fn ljos_test_canon_tmpdir_keep();
    fn ljos_test_boot_home() -> *const c_char;
}

/// `HOME` as this process had it before `main`, symlinks resolved.
/// `None` when it was unset or empty.
#[must_use]
pub fn boot_home() -> Option<&'static std::path::Path> {
    static HOME: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        // SAFETY: the pointer is null or names a NUL-terminated buffer the
        // constructor filled before main and nothing writes again.
        let ptr = unsafe { ljos_test_boot_home() };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: as above.
        let bytes = unsafe { std::ffi::CStr::from_ptr(ptr) }.to_bytes();
        #[cfg(unix)]
        let home = {
            use std::os::unix::ffi::OsStrExt;
            std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
        };
        #[cfg(not(unix))]
        let home = std::path::PathBuf::from(String::from_utf8_lossy(bytes).into_owned());
        Some(home)
    })
    .as_deref()
}

/// Address of the temp-dir setup. Referencing it keeps that object,
/// constructor included.
#[doc(hidden)]
pub const CANON_TMP: unsafe extern "C" fn() = ljos_test_canon_tmpdir_keep;

#[used]
#[allow(dead_code)]
static LJOS_TEST_CANON_TMP: unsafe extern "C" fn() = CANON_TMP;

#[cfg(test)]
mod tests {
    #[test]
    fn a_later_home_does_not_move_boot_home() {
        let _env = super::env_lock();
        let before = super::boot_home().map(std::path::Path::to_path_buf);
        // SAFETY: env_lock restores HOME when this test returns.
        unsafe { std::env::set_var("HOME", "/tmp/ljos-not-the-boot-home") };
        assert_eq!(super::boot_home().map(std::path::Path::to_path_buf), before);
    }

    #[test]
    fn a_home_set_mid_run_moves_no_seat_root_or_ceiling() {
        let _env = super::env_lock();
        let seats = crate::home_seats();
        let ceiling = crate::git_ceiling();
        let temp = tempfile_dir("home-mid-run");
        // SAFETY: env_lock restores HOME when this test returns.
        unsafe { std::env::set_var("HOME", &temp) };
        assert_eq!(crate::home_seats(), seats, "HOME is {}", temp.display());
        assert_eq!(crate::git_ceiling(), ceiling);
        let moved =
            std::env::split_paths(&crate::git_ceiling()).any(|root| root.starts_with(&temp));
        assert!(!moved, "a ceiling followed HOME to {}", temp.display());
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// A `~/.gitconfig` that signs every commit with a program that is not
    /// there fails a plain `git commit`, and not one from [`crate::git`].
    #[test]
    fn a_hostile_home_gitconfig_does_not_reach_the_scratch_git() {
        let _env = super::env_lock();
        let root = tempfile_dir("hostile-gitconfig");
        let home = root.join("home");
        std::fs::create_dir_all(home.join(".config/git")).unwrap();
        let hostile = "[commit]\n\tgpgsign = true\n[gpg]\n\tprogram = /nonexistent/ljos-gpg\n";
        for config in [home.join(".gitconfig"), home.join(".config/git/config")] {
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a git config, not a git hook"
            )]
            std::fs::write(config, hostile).unwrap();
        }
        // SAFETY: env_lock restores these variables when this test returns.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
            std::env::remove_var("GIT_CONFIG_GLOBAL");
            std::env::remove_var("GIT_CONFIG_SYSTEM");
            std::env::remove_var("GIT_CONFIG_NOSYSTEM");
        }
        let repo = root.join("repo");
        let commit = |mut git: std::process::Command| {
            git.arg("-C")
                .arg(&repo)
                .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
                .args(["commit", "-q", "--allow-empty", "-m", "seed"])
                .output()
                .unwrap()
        };
        let init = crate::git()
            .args(["init", "-q"])
            .arg(&repo)
            .output()
            .unwrap();
        assert!(init.status.success(), "{init:?}");
        #[expect(
            clippy::disallowed_methods,
            reason = "a git that reads the login config, to show the config bites"
        )]
        let mut plain = std::process::Command::new("git");
        plain.env(crate::GIT_CEILING, crate::git_ceiling());
        let refused = commit(plain);
        assert!(
            !refused.status.success(),
            "the hostile config did not apply: {refused:?}"
        );
        for (what, git) in [("git", crate::git()), ("git_at", crate::git_at("git"))] {
            let out = commit(git);
            assert!(out.status.success(), "{what}: {out:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A global or system config the process names does not reach this git.
    #[test]
    fn a_git_config_the_process_names_is_dropped() {
        let _env = super::env_lock();
        // SAFETY: env_lock restores these variables when this test returns.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", "/tmp/named-global");
            std::env::set_var("GIT_CONFIG_SYSTEM", "/tmp/named-system");
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "0");
        }
        let cmd = crate::git();
        let val = |key: &str| {
            cmd.get_envs()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.map(std::ffi::OsStr::to_owned))
        };
        assert_eq!(val("GIT_CONFIG_GLOBAL").unwrap().unwrap(), "/dev/null");
        assert_eq!(val("GIT_CONFIG_NOSYSTEM").unwrap().unwrap(), "1");
        assert!(val("GIT_CONFIG_SYSTEM").unwrap().is_none());
    }

    /// The target directory this binary runs from is a ceiling, wherever
    /// `CARGO_TARGET_DIR` put it.
    #[test]
    fn the_build_target_of_this_binary_is_a_ceiling() {
        let exe = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
        let target = crate::build_target().expect("a test binary runs from a target directory");
        assert!(exe.starts_with(&target), "{}", target.display());
        assert!(target.join("CACHEDIR.TAG").is_file() || target.join(".rustc_info.json").is_file());
        let ceilings: Vec<_> = std::env::split_paths(&crate::git_ceiling()).collect();
        assert!(ceilings.contains(&target), "{ceilings:?}");
    }

    fn tempfile_dir(prefix: &str) -> std::path::PathBuf {
        crate::fresh_dir(&std::env::temp_dir(), &format!("ljos-test-boot-{prefix}"))
    }

    #[test]
    fn this_process_left_the_host_cgroup() {
        let text = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
        let runners = ["cursor", "claude", "codex"];
        let names_runner = text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word.len() >= 4 && runners.contains(&word));
        assert!(
            !names_runner,
            "test process still sits in a runner cgroup: {text}"
        );
    }
}
