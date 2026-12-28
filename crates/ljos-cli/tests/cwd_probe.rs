//! A slow working directory must not sit in front of the tracker deadline.
//!
//! `ljos file -p` and `ljos sitting` were run from a FUSE mount. The first
//! stat of that directory, or git opening `.git` there, printed nothing
//! for minutes. A named project leaves that directory unread. A stat that
//! does not answer is given up, and a tracker that does not answer fails
//! with nothing on stdout.

ljos_test_boot::harness!();

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const SLOW: &str = "ljos-slow-cwd";

const SLOWSTAT: &str = r#"
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/stat.h>

static int slow(const char *p) {
    const char *exact = getenv("SLOW_EXACT");
    if (exact && exact[0])
        return p && strcmp(p, exact) == 0;
    return p && strstr(p, "ljos-slow-cwd") != 0;
}

static void hit(void) {
    const char *path = getenv("LJOS_SLOW_HIT");
    int fd;
    if (!path || !path[0]) return;
    fd = open(path, O_CREAT | O_WRONLY | O_APPEND, 0644);
    if (fd < 0) return;
    if (write(fd, "stat\n", 5) < 0) {
    }
    close(fd);
}

/* A later PATH entry is not a hung mount. The walk must not state it
   after an earlier program is the one execvp would run. */
static void watch_path(const char *p) {
    const char *watch;
    const char *mark;
    const char *syncp;
    static int waited;
    int i;
    int fd;
    if (!p) return;
    watch = getenv("LJOS_STAT_WATCH");
    mark = getenv("LJOS_STAT_MARK");
    syncp = getenv("LJOS_STAT_SYNC");
    if (!watch || !watch[0] || !mark || !mark[0] || !syncp || !syncp[0]) return;
    if (strcmp(p, watch) == 0) {
        fd = open(mark, O_CREAT | O_WRONLY | O_CLOEXEC, 0644);
        if (fd >= 0) close(fd);
        return;
    }
    if (strcmp(p, syncp) != 0 || waited) return;
    waited = 1;
    for (i = 0; i < 200; i++) {
        if (access(mark, F_OK) == 0) return;
        usleep(1000);
    }
}

/* The Nth stat of one path. A second stat of a HUD the walk already
   accepted must not become "missing". */
static void nth_pause(const char *p) {
    const char *nth = getenv("SLOW_NTH");
    const char *exact = getenv("SLOW_NTH_PATH");
    static int seen;
    if (!nth || !nth[0] || !exact || !exact[0] || !p || strcmp(p, exact) != 0)
        return;
    seen++;
    if (seen == atoi(nth))
        sleep(2);
}

static void block(const char *p) {
    const char *once = getenv("SLOW_ONCE");
    static int used;
    nth_pause(p);
    if (once && once[0] && p && strcmp(p, once) == 0) {
        if (!used) {
            used = 1;
            hit();
            usleep(800000);
        }
        return;
    }
    if (!slow(p)) return;
    hit();
    sleep(30);
}

int statx(int d, const char *restrict p, int fl, unsigned m, struct statx *restrict b) {
    static int (*real)(int, const char *restrict, int, unsigned, struct statx *restrict);
    if (!real) real = dlsym(RTLD_NEXT, "statx");
    watch_path(p);
    block(p);
    if (!real) return -1;
    return real(d, p, fl, m, b);
}

int stat(const char *restrict p, struct stat *restrict b) {
    static int (*real)(const char *restrict, struct stat *restrict);
    if (!real) real = dlsym(RTLD_NEXT, "stat");
    watch_path(p);
    block(p);
    if (!real) return -1;
    return real(p, b);
}

int lstat(const char *restrict p, struct stat *restrict b) {
    static int (*real)(const char *restrict, struct stat *restrict);
    if (!real) real = dlsym(RTLD_NEXT, "lstat");
    watch_path(p);
    block(p);
    if (!real) return -1;
    return real(p, b);
}

int newfstatat(int d, const char *restrict p, struct stat *restrict b, int fl) {
    static int (*real)(int, const char *restrict, struct stat *restrict, int);
    if (!real) real = dlsym(RTLD_NEXT, "newfstatat");
    watch_path(p);
    block(p);
    if (!real) return -1;
    return real(d, p, b, fl);
}

static char *(*real_realpath)(const char *restrict, char *restrict);

static int exe_is_ljos(void) {
    char buf[256];
    ssize_t n;
    const char *base;
    n = readlink("/proc/self/exe", buf, sizeof buf - 1);
    if (n < 0 || n >= (ssize_t)sizeof buf - 1) return 0;
    buf[n] = 0;
    base = strrchr(buf, '/');
    base = base ? base + 1 : buf;
    return strcmp(base, "ljos") == 0;
}

/* Resolve the next realpath before main. A dlsym from inside realpath
   deadlocks when the loader calls realpath while its lock is held. */
__attribute__((constructor)) static void init_slow_realpath(void) {
    real_realpath = dlsym(RTLD_NEXT, "realpath");
}

char *realpath(const char *restrict p, char *restrict resolved) {
    const char *slow;
    if (!real_realpath) return 0;
    slow = getenv("SLOW_REAL");
    if (slow && slow[0] && p && exe_is_ljos() && strcmp(p, slow) == 0)
        sleep(30);
    return real_realpath(p, resolved);
}

#include <pthread.h>

struct slow_wrap {
    void *(*fn)(void *);
    void *arg;
    useconds_t delay;
};

static void *slow_start(void *raw) {
    struct slow_wrap *w = raw;
    void *(*fn)(void *) = w->fn;
    void *arg = w->arg;
    useconds_t delay = w->delay;
    free(w);
    if (delay > 0)
        usleep(delay);
    return fn(arg);
}

int pthread_create(pthread_t *thread, const pthread_attr_t *attr,
                    void *(*start)(void *), void *arg) {
    static int (*real)(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
    const char *ms;
    struct slow_wrap *w;
    if (!real)
        real = dlsym(RTLD_NEXT, "pthread_create");
    if (!real)
        return -1;
    ms = getenv("SLOW_THREAD_MS");
    if (!ms || !ms[0] || strcmp(ms, "0") == 0)
        return real(thread, attr, start, arg);
    w = malloc(sizeof *w);
    if (!w)
        return -1;
    w->fn = start;
    w->arg = arg;
    w->delay = (useconds_t)atoi(ms) * 1000;
    return real(thread, attr, slow_start, w);
}
"#;

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

fn slow_lib(dir: &Path) -> std::path::PathBuf {
    let src = dir.join("slowstat.c");
    let so = dir.join("slowstat.so");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&src, SLOWSTAT).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("gcc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(&so)
        .arg(&src)
        .output()
        .unwrap_or_else(|err| panic!("gcc: {err}"));
    assert!(
        out.status.success(),
        "gcc slowstat: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    so
}

/// How long a `Seat` run waits before it kills the child and panics.
/// A row that checks the time asserts its own bound, 8 s at most, and
/// that assert prints the child's output. This limit only stops a child
/// that hangs, so it stays well above every bound.
const CHILD_HANG_LIMIT: Duration = Duration::from_secs(20);

struct Seat {
    dir: tempfile::TempDir,
    home: std::path::PathBuf,
    tracker: std::path::PathBuf,
    bin: std::path::PathBuf,
    slow: std::path::PathBuf,
    hit: std::path::PathBuf,
    so: std::path::PathBuf,
}

impl Seat {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let tracker = dir.path().join("tracker");
        let bin = dir.path().join("bin");
        let slow = dir.path().join(SLOW);
        let hit = dir.path().join("slow-hit");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(tracker.join("Software")).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&slow).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        let so = slow_lib(dir.path());
        Self {
            dir,
            home,
            tracker,
            bin,
            slow,
            hit,
            so,
        }
    }

    fn run(&self, cwd: &Path, args: &[&str], extra: &[(&str, &str)]) -> (Output, Duration) {
        self.launch(
            Path::new(env!("CARGO_BIN_EXE_ljos")),
            cwd,
            args,
            extra,
            None,
        )
    }

    /// `program` is the `ljos` this row runs. A sibling `ljos-hud` is the
    /// file beside that binary, so a row that promises the sibling copies
    /// `ljos` into the start directory first.
    fn run_at(
        &self,
        program: &Path,
        cwd: &Path,
        args: &[&str],
        extra: &[(&str, &str)],
    ) -> (Output, Duration) {
        self.launch(program, cwd, args, extra, None)
    }

    fn run_io(
        &self,
        cwd: &Path,
        args: &[&str],
        extra: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> (Output, Duration) {
        self.launch(
            Path::new(env!("CARGO_BIN_EXE_ljos")),
            cwd,
            args,
            extra,
            input,
        )
    }

    fn launch(
        &self,
        program: &Path,
        cwd: &Path,
        args: &[&str],
        extra: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> (Output, Duration) {
        let path = format!("{}:/usr/bin:/bin", self.bin.display());
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(cwd)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", path)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", self.dir.path().join("run"))
            .env("LJOS_SEAT", "ada")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .env("VISSUE_ROOT", &self.tracker)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if input.is_some() {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        std::fs::create_dir_all(self.dir.path().join("run")).unwrap();
        // An empty value removes the variable, which is how a test clears
        // one Seat set above. `"\u{1}"` sets it to an empty string so a
        // test can leave `TMPDIR` set and empty.
        for (key, value) in extra {
            if *value == "\u{1}" {
                cmd.env(key, "");
            } else if value.is_empty() {
                cmd.env_remove(key);
            } else {
                cmd.env(key, value);
            }
        }
        let started = Instant::now();
        let mut child = cmd.spawn().unwrap();
        if let Some(bytes) = input {
            if let Some(mut pipe) = child.stdin.take() {
                use std::io::Write as _;
                let _ = pipe.write_all(bytes);
            }
        }
        let limit = CHILD_HANG_LIMIT;
        let status = loop {
            if started.elapsed() > limit {
                let _ = child.kill();
                let _ = child.wait();
                panic!(
                    "still running after {limit:?}: cwd {} args {args:?}",
                    cwd.display()
                );
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(Duration::from_millis(30)),
                Err(err) => panic!("{err}"),
            }
        };
        let took = started.elapsed();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        if let Some(mut pipe) = child.stdout.take() {
            use std::io::Read as _;
            let _ = pipe.read_to_end(&mut stdout);
        }
        if let Some(mut pipe) = child.stderr.take() {
            use std::io::Read as _;
            let _ = pipe.read_to_end(&mut stderr);
        }
        let out = Output {
            status,
            stdout,
            stderr,
        };
        (out, took)
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "mode 0300 cannot be restored by change_mode, which opens the directory for reading"
)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
}

#[test]
fn a_named_project_does_not_state_a_slow_working_directory() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let (out, took) = seat.run(
        &seat.slow,
        &["file", "-p", "demo", "--top", "a title"],
        &[
            ("LD_PRELOAD", seat.so.to_str().unwrap()),
            ("LJOS_SLOW_HIT", seat.hit.to_str().unwrap()),
        ],
    );
    let said = text(&out);
    assert!(
        took < Duration::from_secs(5),
        "file waited {took:?}\n{said}"
    );
    assert!(!seat.hit.exists(), "the slow directory was stated\n{said}");
    assert!(out.status.success(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "demo-abcd",
        "{said}"
    );
}

#[test]
fn a_slow_stat_of_an_unnamed_directory_is_given_up() {
    let seat = Seat::new();
    script(&seat.bin, "vissue", "#!/bin/sh\nexec sleep 30\n");
    let (out, took) = seat.run(
        &seat.slow,
        &["file", "--top", "a title"],
        &[
            ("LD_PRELOAD", seat.so.to_str().unwrap()),
            ("LJOS_SLOW_HIT", seat.hit.to_str().unwrap()),
            ("VISSUE_ROOT", ""),
        ],
    );
    let said = text(&out);
    assert!(
        took < Duration::from_secs(5),
        "file waited {took:?}\n{said}"
    );
    assert!(seat.hit.exists(), "the probe never ran\n{said}");
}

#[test]
fn a_fifo_git_link_does_not_hold_a_named_project() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let cwd = seat.dir.path().join("fifo-cwd");
    std::fs::create_dir_all(&cwd).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let made = Command::new("mkfifo")
        .arg(cwd.join(".git"))
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo");
    let (out, took) = seat.run(&cwd, &["file", "-p", "demo", "--top", "a title"], &[]);
    let said = text(&out);
    assert!(
        took < Duration::from_secs(5),
        "file waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "demo-abcd");
}

#[test]
fn a_tracker_that_does_not_answer_prints_nothing_and_fails() {
    let seat = Seat::new();
    script(&seat.bin, "vissue", "#!/bin/sh\nexec sleep 60\n");
    let cwd = seat.dir.path().join("fast");
    std::fs::create_dir_all(&cwd).unwrap();
    let (out, took) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("LJOS_TRACKER_LOCK_WAIT", "1")],
    );
    let said = text(&out);
    assert!(
        took < Duration::from_secs(8),
        "file waited {took:?}\n{said}"
    );
    assert!(!out.status.success(), "{said}");
    assert!(
        String::from_utf8_lossy(&out.stdout).trim().is_empty(),
        "stdout was {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        said.contains("tracker did not answer in 1s; the tracker was not written, so run it again"),
        "{said}"
    );
}

#[test]
fn an_umbrella_file_does_not_open_every_child_board() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nprintf '%s\\n' 'Software-abcd  TODO  [#C]  a title'\n",
    );
    let nested = seat.tracker.join("Software/alpha/deep");
    std::fs::create_dir_all(&nested).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let made = Command::new("mkfifo")
        .arg(nested.join("issues.org"))
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo");
    let cwd = seat.dir.path().join("fast");
    std::fs::create_dir_all(&cwd).unwrap();
    let (out, took) = seat.run(
        &cwd,
        &["file", "-p", "Software", "--top", "a title"],
        &[("LJOS_TRACKER_GIT", "commit")],
    );
    let said = text(&out);
    assert!(
        took < Duration::from_secs(5),
        "file opened a child board and waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Software-abcd");
}

#[test]
fn a_parked_working_directory_is_removed_when_the_command_ends() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let cwd = seat.dir.path().join("fast");
    let tmp = seat.dir.path().join("tmp");
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp_env = tmp.to_str().unwrap();
    let (ok_out, _) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("TMPDIR", tmp_env)],
    );
    assert!(ok_out.status.success(), "file: {}", text(&ok_out));
    let (err_out, _) = seat.run(&cwd, &["file", "-p", "demo"], &[("TMPDIR", tmp_env)]);
    assert!(
        !err_out.status.success(),
        "file without a title exited 0: {}",
        text(&err_out)
    );
    let left: Vec<String> = std::fs::read_dir(&tmp)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("ljos-cwd-"))
        .collect();
    assert!(
        left.is_empty(),
        "parked working directories remained: {left:?}"
    );
    let rel = cwd.join("reltmp");
    std::fs::create_dir_all(&rel).unwrap();
    let (rel_out, _) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("TMPDIR", "reltmp")],
    );
    assert!(
        rel_out.status.success()
            && std::fs::read_dir(&rel)
                .unwrap()
                .flatten()
                .all(|entry| { !entry.file_name().to_string_lossy().starts_with("ljos-cwd-") }),
        "relative TMPDIR: {}",
        text(&rel_out)
    );
    let panel = seat.bin.join("panel-bin");
    script(
        &seat.bin,
        "panel-bin",
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > panel-argv\nseen=0\ni=0\nwhile [ \"$i\" -lt 150 ]; do\n  have=0\n  for d in \"$TMPDIR\"/ljos-cwd-*; do\n    if [ -d \"$d\" ]; then\n      have=1\n      seen=1\n    fi\n  done\n  if [ \"$seen\" -eq 1 ] && [ \"$have\" -eq 0 ]; then\n    break\n  fi\n  i=$((i + 1))\n  sleep 0.02\ndone\ntouch child-ran\n",
    );
    let (hook_out, _) = seat.run_io(
        &seat.slow,
        &["hook"],
        &[
            ("TMPDIR", tmp_env),
            ("LJOS_PANEL_BIN", panel.to_str().unwrap()),
            ("LD_PRELOAD", seat.so.to_str().unwrap()),
            ("LJOS_SLOW_HIT", seat.hit.to_str().unwrap()),
        ],
        Some(
            br#"{"hook_event_name":"UserPromptSubmit","prompt":"which is right","cursor_version":"1","conversation_id":"c-park"}"#,
        ),
    );
    let marker = seat.tracker.join("child-ran");
    // The panel script polls for 3s when it never sees the parked
    // directory. This ceiling is not that deadline.
    let marked = Instant::now();
    while !marker.is_file() && marked.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        marker.is_file(),
        "detached child did not run after exit: {}",
        text(&hook_out)
    );
    let argv = std::fs::read_to_string(seat.tracker.join("panel-argv")).unwrap_or_default();
    let args: Vec<&str> = argv.lines().collect();
    assert!(
        !args.iter().any(|arg| arg.contains("ljos-cwd-")),
        "parked directory in panel argv: {argv}"
    );
    let cwd_at = args
        .iter()
        .position(|arg| *arg == "--cwd")
        .expect("open-panel cwd");
    let panel_dir = args.get(cwd_at + 1).copied().unwrap_or("");
    assert!(
        Path::new(panel_dir).is_dir(),
        "panel --cwd is not a directory: {panel_dir}\n{argv}"
    );
    let swap_tmp = seat.dir.path().join("swap-tmp");
    std::fs::create_dir_all(&swap_tmp).unwrap();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nsleep 0.4\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let swap_watch = swap_tmp.clone();
    let watcher = std::thread::spawn(move || {
        use std::os::unix::fs::MetadataExt as _;
        let start = Instant::now();
        let parked = loop {
            if start.elapsed() > Duration::from_secs(2) {
                return None;
            }
            let found = std::fs::read_dir(&swap_watch).ok().and_then(|rd| {
                rd.flatten()
                    .find(|entry| entry.file_name().to_string_lossy().starts_with("ljos-cwd-"))
            });
            if let Some(entry) = found {
                break entry.path();
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let before = std::fs::symlink_metadata(&parked).ok()?.ino();
        std::fs::remove_dir(&parked).ok()?;
        std::fs::create_dir(&parked).ok()?;
        let after = std::fs::symlink_metadata(&parked).ok()?.ino();
        (before != after).then_some((parked, after))
    });
    let (swap_out, _) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("TMPDIR", swap_tmp.to_str().unwrap())],
    );
    let swapped = watcher.join().expect("swap watcher");
    assert!(swap_out.status.success(), "swap: {}", text(&swap_out));
    let (swapped_path, swapped_ino) = swapped.expect("parked directory was not replaced");
    let swapped_meta =
        std::fs::symlink_metadata(&swapped_path).expect("replaced directory removed");
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(&swapped_meta),
        swapped_ino
    );
}

#[test]
fn a_retargeted_tmpdir_symlink_leaves_the_foreign_directory() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nsleep 0.6\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let cwd = seat.dir.path().join("fast");
    let dir_a = seat.dir.path().join("A");
    let dir_b = seat.dir.path().join("B");
    let link = seat.dir.path().join("tmp-link");
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "links a directory that is not a git hook"
    )]
    std::os::unix::fs::symlink(&dir_a, &link).unwrap();
    let watch_a = dir_a.clone();
    let watch_b = dir_b.clone();
    let watch_link = link.clone();
    let watcher = std::thread::spawn(move || {
        use std::os::unix::fs::MetadataExt as _;
        let start = Instant::now();
        let parked = loop {
            if start.elapsed() > Duration::from_secs(2) {
                return None;
            }
            let found = std::fs::read_dir(&watch_a).ok().and_then(|rd| {
                rd.flatten()
                    .find(|entry| entry.file_name().to_string_lossy().starts_with("ljos-cwd-"))
            });
            if let Some(entry) = found {
                break entry.path();
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let name = parked.file_name()?.to_os_string();
        let original_ino = std::fs::symlink_metadata(&parked).ok()?.ino();
        let moved = watch_b.join(&name);
        #[expect(
            clippy::disallowed_methods,
            reason = "moves a directory that is not a git hook"
        )]
        std::fs::rename(&parked, &moved).ok()?;
        std::fs::create_dir(&parked).ok()?;
        let foreign_ino = std::fs::symlink_metadata(&parked).ok()?.ino();
        if foreign_ino == original_ino {
            return None;
        }
        std::fs::remove_file(&watch_link).ok()?;
        #[expect(
            clippy::disallowed_methods,
            reason = "links a directory that is not a git hook"
        )]
        std::os::unix::fs::symlink(&watch_b, &watch_link).ok()?;
        Some((name, foreign_ino, original_ino, moved))
    });
    let (out, _) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("TMPDIR", link.to_str().unwrap())],
    );
    let swapped = watcher.join().expect("retarget watcher");
    assert!(out.status.success(), "retarget: {}", text(&out));
    let (name, foreign_ino, original_ino, moved) =
        swapped.expect("parked directory was not retargeted");
    let foreign = dir_a.join(&name);
    let foreign_meta = std::fs::symlink_metadata(&foreign).expect("foreign directory removed");
    assert!(foreign_meta.is_dir(), "foreign entry is not a directory");
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(&foreign_meta),
        foreign_ino
    );
    let original_meta = std::fs::symlink_metadata(&moved).expect("original directory removed");
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(&original_meta),
        original_ino
    );
}

#[test]
fn a_cwd_named_ljos_cwd_still_uses_a_relative_tmpdir() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nsleep 0.4\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let cwd = seat.dir.path().join("ljos-cwd-work");
    let rel = cwd.join("reltmp");
    std::fs::create_dir_all(&rel).unwrap();
    let watch = rel.clone();
    let watcher = std::thread::spawn(move || {
        let start = Instant::now();
        loop {
            if start.elapsed() > Duration::from_secs(2) {
                return None;
            }
            let found = std::fs::read_dir(&watch).ok().and_then(|rd| {
                rd.flatten()
                    .find(|entry| entry.file_name().to_string_lossy().starts_with("ljos-cwd-"))
            });
            if let Some(entry) = found {
                return Some(entry.path());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let (out, _) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("TMPDIR", "reltmp")],
    );
    let seen = watcher.join().expect("relative watcher");
    assert!(out.status.success(), "named cwd: {}", text(&out));
    let parked = seen.expect("relative TMPDIR was not used");
    assert!(
        !parked.exists(),
        "parked directory remained: {}",
        parked.display()
    );
}

#[test]
fn an_unreadable_tmpdir_does_not_keep_the_parked_directory() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        "#!/bin/sh\nprintf '%s\\n' 'demo-abcd  TODO  [#C]  a title'\n",
    );
    let cwd = seat.dir.path().join("fast");
    let tmp = seat.dir.path().join("tmp-0300");
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::create_dir_all(&tmp).unwrap();
    set_mode(&tmp, 0o300);
    let (out, _) = seat.run(
        &cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[("TMPDIR", tmp.to_str().unwrap())],
    );
    set_mode(&tmp, 0o700);
    assert!(out.status.success(), "mode 0300: {}", text(&out));
    let left: Vec<String> = std::fs::read_dir(&tmp)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("ljos-cwd-"))
        .collect();
    assert!(
        left.is_empty(),
        "parked working directories remained: {left:?}"
    );
}

/// `TMPDIR` that is relative, empty, or a missing relative path, with
/// `XDG_RUNTIME_DIR` unset. The runtime directory must not be created
/// inside the parked directory, and that directory must be gone on exit.
#[test]
fn an_unresolved_tmpdir_does_not_keep_the_parked_directory() {
    let seat = Seat::new();
    script(
        &seat.bin,
        "vissue",
        r#"#!/bin/sh
printf '%s\n' "$TMPDIR" > "$VISSUE_ROOT/seen-tmpdir"
name="ljos-cwd-$PPID"
for base in "$TMPDIR" "$LJOS_PARK_WATCH" /tmp; do
  if [ -n "$base" ] && [ -d "$base/$name" ]; then
    printf '%s\n' "$base/$name" > "$VISSUE_ROOT/seen-park"
    break
  fi
done
printf '%s\n' 'demo-abcd  TODO  [#C]  a title'
"#,
    );
    let cwd = seat.dir.path().join("fast");
    let rel = cwd.join("reltmp");
    std::fs::create_dir_all(&rel).unwrap();
    // Empty and missing relative values still park under the platform
    // default. The child keeps the bytes it was given.
    check_unresolved_tmpdir(&seat, &cwd, "reltmp", &rel, "reltmp");
    check_unresolved_tmpdir(&seat, &cwd, "\u{1}", Path::new("/tmp"), "");
    check_unresolved_tmpdir(&seat, &cwd, "missing-rel", Path::new("/tmp"), "missing-rel");
}

fn check_unresolved_tmpdir(
    seat: &Seat,
    cwd: &Path,
    tmpdir: &str,
    watch: &Path,
    expect_bytes: &str,
) {
    let seen_tmp_path = seat.tracker.join("seen-tmpdir");
    let seen_park_path = seat.tracker.join("seen-park");
    let _ = std::fs::remove_file(&seen_tmp_path);
    let _ = std::fs::remove_file(&seen_park_path);
    let (out, _) = seat.run(
        cwd,
        &["file", "-p", "demo", "--top", "a title"],
        &[
            ("XDG_RUNTIME_DIR", ""),
            ("TMPDIR", tmpdir),
            ("LJOS_PARK_WATCH", watch.to_str().unwrap()),
        ],
    );
    assert!(out.status.success(), "tmpdir {tmpdir:?}: {}", text(&out));
    let seen_tmp = std::fs::read_to_string(&seen_tmp_path).unwrap_or_default();
    let seen_tmp = seen_tmp.trim_end_matches('\n');
    let parked = read_trim(&seen_park_path);
    assert_eq!(seen_tmp, expect_bytes, "TMPDIR bytes for {tmpdir:?}");
    assert!(
        Path::new(&parked).starts_with(watch),
        "parked {parked} is not under {}",
        watch.display()
    );
    assert!(
        !seen_tmp
            .split('/')
            .any(|part| part.starts_with("ljos-cwd-")),
        "runtime temp is inside the parked directory: {seen_tmp}"
    );
    assert!(
        Path::new(&parked)
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("ljos-cwd-")),
        "did not park with TMPDIR {tmpdir:?}: {}",
        text(&out)
    );
    // The bytes stay relative or empty, so a create lands inside the
    // parked directory and that directory need not be empty on exit.
    let _ = std::fs::remove_dir_all(parked);
}

/// `ljos hud` parks and then execs, which skips atexit. The process cwd
/// stays the parked directory. Base does not move it onto the tracker,
/// and the directory remains.
#[test]
fn hud_exec_keeps_the_parked_directory() {
    let seat = Seat::new();
    let hud = seat.bin.join("ljos-hud");
    script(
        &seat.bin,
        "ljos-hud",
        "#!/bin/sh\npwd -P > \"$VISSUE_ROOT/hud-cwd\"\nexit 0\n",
    );
    let tmp = seat.dir.path().join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let (out, _) = seat.run(
        &seat.slow,
        &["hud", "--foreground"],
        &[
            ("TMPDIR", tmp.to_str().unwrap()),
            ("LJOS_HUD_BIN", hud.to_str().unwrap()),
            ("LD_PRELOAD", seat.so.to_str().unwrap()),
            ("LJOS_SLOW_HIT", seat.hit.to_str().unwrap()),
        ],
    );
    let recorded = read_trim(&seat.tracker.join("hud-cwd"));
    assert!(!recorded.is_empty(), "hud did not exec: {}", text(&out));
    assert!(
        Path::new(&recorded)
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("ljos-cwd-")),
        "exec left the parked directory: {recorded}"
    );
    assert!(
        Path::new(&recorded).is_dir(),
        "parked directory was removed: {recorded}"
    );
    assert_ne!(
        canon(Path::new(&recorded)),
        canon(&seat.tracker),
        "exec cwd"
    );
    let left: Vec<_> = ljos_names(&tmp)
        .into_iter()
        .filter(|name| name.starts_with("ljos-cwd-"))
        .collect();
    assert!(
        left.iter().any(|name| recorded.ends_with(name.as_str())),
        "parked directory missing: {left:?} recorded {recorded}\n{}",
        text(&out)
    );
}

/// A fast `ljos hud` stays in the directory it started in. A relative
/// `TMPDIR`, `VISSUE_ROOT`, or `LJOS_HUD_BIN` still names that directory,
/// and a tracker that cannot be searched is not entered.
#[test]
fn hud_keeps_the_start_directory_unless_it_parked() {
    let seat = Seat::new();
    let work = seat.dir.path().join("work");
    let reltmp = work.join("reltmp");
    let reltracker = work.join("reltracker");
    let mark = seat.dir.path().join("mark");
    for path in [&reltmp, &reltracker, &mark] {
        std::fs::create_dir_all(path).unwrap();
    }
    write_file(&reltracker.join("vissue.toml"), "prefix = \"Software\"\n");
    script(
        &work,
        "hud-rel",
        r#"#!/bin/sh
printf '%s\n' FROM_START > "$LJOS_MARK/which"
pwd -P > "$LJOS_MARK/pwd"
printf '%s\n' "$TMPDIR" > "$LJOS_MARK/tmp"
printf '%s\n' "$VISSUE_ROOT" > "$LJOS_MARK/root"
if [ -d "$VISSUE_ROOT" ]; then printf dir > "$LJOS_MARK/root-kind"
else printf missing > "$LJOS_MARK/root-kind"; fi
if [ -n "$TMPDIR" ]; then
  mkdir -p -- "$TMPDIR"
  : > "$TMPDIR/hud-marker" || true
fi
exit 0
"#,
    );
    script(
        &seat.tracker,
        "hud-rel",
        "#!/bin/sh\nprintf '%s\\n' FROM_TRACKER > \"$LJOS_MARK/which\"\nexit 0\n",
    );
    let mark_s = mark.to_str().unwrap();
    let (out, _) = seat.run(
        &work,
        &["hud", "--foreground"],
        &[
            ("XDG_RUNTIME_DIR", ""),
            ("TMPDIR", "reltmp"),
            ("VISSUE_ROOT", "reltracker"),
            ("LJOS_HUD_BIN", "./hud-rel"),
            ("LJOS_MARK", mark_s),
        ],
    );
    assert!(out.status.success(), "relative hud: {}", text(&out));
    let expect = canon(&work);
    assert_eq!(
        read_trim(&mark.join("which")),
        "FROM_START",
        "ran the tracker binary"
    );
    assert_eq!(
        canon(Path::new(&read_trim(&mark.join("pwd")))),
        expect,
        "hud left the start directory"
    );
    assert_eq!(read_trim(&mark.join("root")), "reltracker");
    assert_eq!(read_trim(&mark.join("root-kind")), "dir");
    assert_eq!(read_trim(&mark.join("tmp")), "reltmp");
    assert!(
        reltmp.join("hud-marker").is_file(),
        "marker left the start dir"
    );
    assert!(
        !seat.tracker.join("reltmp/hud-marker").exists(),
        "marker landed in the tracker"
    );

    for name in ["which", "pwd", "tmp", "root", "root-kind"] {
        let _ = std::fs::remove_file(mark.join(name));
    }
    let _ = std::fs::remove_file(reltmp.join("hud-marker"));
    let nox = seat.dir.path().join("nox");
    std::fs::create_dir_all(&nox).unwrap();
    set_mode(&nox, 0o644);
    let (out, _) = seat.run(
        &work,
        &["hud", "--foreground"],
        &[
            ("XDG_RUNTIME_DIR", ""),
            ("TMPDIR", mark_s),
            ("VISSUE_ROOT", nox.to_str().unwrap()),
            ("LJOS_HUD_BIN", work.join("hud-rel").to_str().unwrap()),
            ("LJOS_MARK", mark_s),
        ],
    );
    set_mode(&nox, 0o755);
    assert!(out.status.success(), "mode 644 tracker: {}", text(&out));
    assert_eq!(read_trim(&mark.join("which")), "FROM_START");
    assert_eq!(
        canon(Path::new(&read_trim(&mark.join("pwd")))),
        expect,
        "hud entered an unsearchable directory"
    );
}

/// A home inside a relative `TMPDIR` is not a sandbox after a slow start
/// makes that value absolute. The directory must sit outside the fixed
/// temp roots, or this promise is not what the run measured.
#[test]
fn remember_keeps_a_home_under_a_relative_tmpdir() {
    let root = guard_root();
    let _keep = RmDir(&root);
    let proj = root.join("proj");
    let tracker = root.join("tracker");
    std::fs::create_dir_all(proj.join("reltmp/home")).unwrap();
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    write_file(&tracker.join("vissue.toml"), "prefix = \"Software\"\n");
    let so = slow_lib(&root);
    let proj = canon(&proj);
    let home = proj.join("reltmp/home");
    std::fs::create_dir_all(&home).unwrap();
    let tracker = canon(&tracker);
    for (home, tmpdir) in [(&proj, "."), (&home, "reltmp")] {
        remember_once(&proj, home, tmpdir, &tracker, &so);
    }
}

fn remember_once(cwd: &Path, home: &Path, tmpdir: &str, tracker: &Path, so: &Path) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.arg("remember")
        .arg("probe")
        .current_dir(cwd)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("TMPDIR", tmpdir)
        .env("VISSUE_ROOT", tracker)
        .env("LD_PRELOAD", so)
        .env("SLOW_EXACT", cwd)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_TRACKER_GIT", "off")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let started = Instant::now();
    let mut child = cmd.spawn().unwrap();
    let status = loop {
        if started.elapsed() > Duration::from_secs(4) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(err) => panic!("{err}"),
        }
    };
    let mut stderr = Vec::new();
    if let Some(mut pipe) = child.stderr.take() {
        use std::io::Read as _;
        let _ = pipe.read_to_end(&mut stderr);
    }
    let err = String::from_utf8_lossy(&stderr);
    assert!(status.is_some(), "remember did not finish: {err}");
    assert!(
        !err.contains("memory and the command guard are off"),
        "relative TMPDIR became a sandbox ({status:?}): {err}"
    );
}

/// Directory for the cwd probe.
///
/// `guard_base` returns `target/cwdleak-guard` when `target` is outside
/// the temp roots. It returns `home/.cache/ljos-cwdleak-guard` when
/// `target` is inside a temp root, `home` is set, and that cache is
/// outside the temp roots. It returns `target/cwdleak-guard` when `home`
/// is absent or that cache is inside a temp root.
fn guard_base(target: &Path, home: Option<&Path>) -> PathBuf {
    let temp = |path: &Path| ljos_cli::bookkeep::path_is_temp(Some(path));
    if !temp(target) {
        return target.join("cwdleak-guard");
    }
    if let Some(home) = home {
        let cache = home.join(".cache/ljos-cwdleak-guard");
        if !temp(&cache) {
            return cache;
        }
    }
    target.join("cwdleak-guard")
}

fn guard_root() -> PathBuf {
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from);
    let base = guard_base(&ljos_cli::cargo_target_dir(), home.as_deref());
    std::fs::create_dir_all(&base).unwrap();
    let base = canon(&base);
    assert!(
        !ljos_cli::bookkeep::path_is_temp(Some(&base)),
        "sandbox {} is under a temp root",
        base.display()
    );
    let path = base.join(std::process::id().to_string());
    std::fs::create_dir_all(&path).unwrap();
    canon(&path)
}

#[test]
fn a_target_dir_under_a_temp_root_uses_the_home_cache() {
    let home = Path::new("/home/ada");
    for root in ["/tmp", "/var/tmp", "/private/tmp", "/dev/shm"] {
        let target = Path::new(root).join("cargo-target");
        let base = guard_base(&target, Some(home));
        assert_eq!(base, home.join(".cache/ljos-cwdleak-guard"), "{root}");
        assert!(
            !ljos_cli::bookkeep::path_is_temp(Some(&base)),
            "{}",
            base.display()
        );
    }
    let kept = Path::new("/work/ljos/target");
    if !ljos_cli::bookkeep::path_is_temp(Some(kept)) {
        assert_eq!(guard_base(kept, Some(home)), kept.join("cwdleak-guard"));
    }
    let both = guard_base(Path::new("/tmp/cargo-target"), Some(Path::new("/tmp/home")));
    assert_eq!(both, Path::new("/tmp/cargo-target/cwdleak-guard"));
}

const TARGET_CHILD: &str = "LJOS_CWD_TARGET_CHILD";

fn target_child(label: &str) -> bool {
    std::env::var_os(TARGET_CHILD).is_some_and(|value| value == label)
}

fn rerun_exact(test: &str, label: &str, target: Option<&str>) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(TARGET_CHILD, label)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match target {
        Some(dir) => {
            cmd.env("CARGO_TARGET_DIR", dir);
        }
        None => {
            cmd.env_remove("CARGO_TARGET_DIR");
        }
    }
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{label}\n{stderr}\n{stdout}");
}

/// This test passes the absolute runtime value `/tmp/ljos-sopl-runtime`
/// to `cargo_target_from` and, in the child, to `guard_base`.
/// `cargo_target_dir` equals that path. `guard_base` of that path with
/// home `/home/ada` is `/home/ada/.cache/ljos-cwdleak-guard`.
#[test]
fn a_runtime_cargo_target_dir_reaches_guard_base() {
    if target_child("runtime") {
        let dir = ljos_cli::cargo_target_dir();
        let want = PathBuf::from(std::env::var_os("CARGO_TARGET_DIR").expect("CARGO_TARGET_DIR"));
        assert_eq!(dir, want);
        let home = Path::new("/home/ada");
        assert_eq!(
            guard_base(&dir, Some(home)),
            home.join(".cache/ljos-cwdleak-guard")
        );
        return;
    }
    let runtime = std::ffi::OsStr::new("/tmp/ljos-sopl-runtime");
    assert_eq!(
        ljos_cli::cargo_target_from(Some(runtime), Some("/work/ljos/compiled-target")),
        PathBuf::from(runtime)
    );
    rerun_exact(
        "a_runtime_cargo_target_dir_reaches_guard_base",
        "runtime",
        Some("/tmp/ljos-sopl-runtime"),
    );
}

/// With the runtime variable empty, an absolute compiled
/// `option_env!("CARGO_TARGET_DIR")` stays that path. A relative
/// compiled value goes through the present-root check, which expects
/// `exe_layout_root`. `guard_base` classifies the path
/// `cargo_target_dir` returns.
#[test]
fn a_compiled_cargo_target_dir_reaches_guard_base() {
    if target_child("compiled") {
        assert!(std::env::var_os("CARGO_TARGET_DIR").is_none());
        let dir = ljos_cli::cargo_target_dir();
        if let Some(compiled) = option_env!("CARGO_TARGET_DIR").filter(|dir| !dir.is_empty()) {
            let stored = PathBuf::from(compiled);
            if stored.is_absolute() {
                assert_eq!(dir, stored, "compiled `CARGO_TARGET_DIR`");
            } else {
                assert_relative_value_is_written_target(std::ffi::OsStr::new(compiled));
            }
        }
        let home = Path::new("/home/ada");
        let base = guard_base(&dir, Some(home));
        if ljos_cli::bookkeep::path_is_temp(Some(&dir)) {
            assert_eq!(base, home.join(".cache/ljos-cwdleak-guard"));
        } else {
            assert_eq!(base, dir.join("cwdleak-guard"));
        }
        return;
    }
    let compiled = "/work/ljos/compiled-target";
    let empty = std::ffi::OsString::new();
    assert_eq!(
        ljos_cli::cargo_target_from(Some(empty.as_os_str()), Some(compiled)),
        PathBuf::from(compiled)
    );
    assert_eq!(
        ljos_cli::cargo_target_from(None, Some(compiled)),
        PathBuf::from(compiled)
    );
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    assert_eq!(
        ljos_cli::cargo_target_from(None, None),
        fallback,
        "`CARGO_MANIFEST_DIR` joined with `../../target`"
    );
    assert_eq!(
        ljos_cli::cargo_target_from(None, Some("")),
        fallback,
        "an empty compiled value uses the same fallback"
    );
    let home = Path::new("/home/ada");
    let temp_compiled = PathBuf::from("/tmp/ljos-sopl-compiled");
    assert_eq!(
        guard_base(&temp_compiled, Some(home)),
        home.join(".cache/ljos-cwdleak-guard")
    );
    let src = include_str!("../src/cwd_probe.rs");
    let at = src
        .find("pub fn cargo_target_dir(")
        .expect("cargo_target_dir");
    let rest = &src[at + 1..];
    let end = rest
        .find("\npub fn ")
        .map(|rel| at + 1 + rel)
        .unwrap_or(src.len());
    let body = strip_line_and_block_comments(&src[at..end]);
    assert!(
        body.contains("cargo_target_from(runtime.as_deref(), option_env!(\"CARGO_TARGET_DIR\"))"),
        "{body}"
    );
    let runtime = body
        .find("var_os(\"CARGO_TARGET_DIR\")")
        .expect("runtime read");
    let compiled_at = body
        .find("option_env!(\"CARGO_TARGET_DIR\")")
        .expect("compiled read");
    assert!(
        runtime < compiled_at,
        "runtime {runtime} compiled {compiled_at}"
    );
    rerun_exact(
        "a_compiled_cargo_target_dir_reaches_guard_base",
        "compiled",
        None,
    );
}

/// Round-1 walk from the parent of `exe`, at most four directories.
/// Each tagged directory is the result so far. The walk stops at an
/// untagged directory after a tag. With no tag, the result is the
/// parent of `<profile>`.
fn round1_target_dir(exe: &Path) -> Option<PathBuf> {
    let mut dir = exe.parent()?.to_path_buf();
    let mut found: Option<PathBuf> = None;
    for _ in 0..4 {
        if dir.join("CACHEDIR.TAG").is_file() {
            found = Some(dir.clone());
        } else if found.is_some() {
            break;
        }
        if !dir.pop() {
            break;
        }
    }
    if let Some(found) = found {
        return Some(found);
    }
    let mut dir = exe.parent()?.to_path_buf();
    if dir.file_name().is_some_and(|name| name == "deps") {
        dir.pop();
    }
    if !dir.pop() || dir.as_os_str().is_empty() {
        return None;
    }
    Some(dir)
}

fn write_cache_tag(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    write_file(
        &dir.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    );
}

fn exe_at(dir: &Path, tail: &[&str]) -> PathBuf {
    let mut path = dir.to_path_buf();
    for part in tail {
        path.push(part);
    }
    path
}

fn assert_written_dir(exe: &Path, want: &Path) {
    assert_eq!(
        ljos_cli::exe_layout_root(exe).as_deref(),
        Some(want),
        "{}",
        exe.display()
    );
    assert_ne!(
        round1_target_dir(exe).as_deref(),
        Some(want),
        "{}",
        exe.display()
    );
}

/// A relative stored path becomes `exe_layout_root` when that root is
/// present. This check expects that present root, and the result is
/// absolute. It asserts `exe.starts_with(&dir)`, and it asserts
/// `dir != joined` when `exe.starts_with(&joined)` is false.
/// `a_missing_executable_keeps_a_relative_stored_path` in
/// `crates/ljos-cli/src/cwd_probe.rs` keeps the relative stored path
/// when `current_exe` fails.
fn assert_relative_value_is_written_target(raw: &std::ffi::OsStr) {
    let stored = Path::new(raw);
    assert!(!stored.is_absolute(), "{}", stored.display());
    let exe = std::env::current_exe().expect("`current_exe`");
    let want = ljos_cli::exe_layout_root(&exe).expect("layout root");
    let dir = ljos_cli::cargo_target_dir();
    assert_eq!(dir, want);
    assert!(dir.is_absolute(), "{}", dir.display());
    assert!(exe.starts_with(&dir), "{}", dir.display());
    let joined = std::env::current_dir().expect("cwd").join(raw);
    if !exe.starts_with(&joined) {
        assert_ne!(dir, joined, "{}", joined.display());
    }
}

/// A relative runtime `CARGO_TARGET_DIR` and a relative compiled
/// `option_env!("CARGO_TARGET_DIR")` become `exe_layout_root` when that
/// root is present. The compiled child runs when the captured value is
/// relative. This test expects that present root.
/// `a_missing_executable_keeps_a_relative_stored_path` in
/// `crates/ljos-cli/src/cwd_probe.rs` keeps the relative stored path
/// when `current_exe` fails.
#[test]
fn a_relative_cargo_target_dir_is_the_directory_cargo_wrote() {
    if target_child("rel-runtime") {
        let raw = std::env::var_os("CARGO_TARGET_DIR").expect("`CARGO_TARGET_DIR`");
        assert_relative_value_is_written_target(&raw);
        return;
    }
    if target_child("rel-compiled") {
        assert!(std::env::var_os("CARGO_TARGET_DIR").is_none());
        let Some(compiled) = option_env!("CARGO_TARGET_DIR").filter(|dir| !dir.is_empty()) else {
            panic!("compiled `CARGO_TARGET_DIR`");
        };
        assert_relative_value_is_written_target(std::ffi::OsStr::new(compiled));
        return;
    }
    if let Some(raw) = std::env::var_os("CARGO_TARGET_DIR")
        .filter(|raw| !raw.is_empty() && !Path::new(raw).is_absolute())
    {
        assert_relative_value_is_written_target(&raw);
    }
    if option_env!("CARGO_TARGET_DIR")
        .is_some_and(|dir| !dir.is_empty() && !Path::new(dir).is_absolute())
    {
        rerun_exact(
            "a_relative_cargo_target_dir_is_the_directory_cargo_wrote",
            "rel-compiled",
            None,
        );
    }
    rerun_exact(
        "a_relative_cargo_target_dir_is_the_directory_cargo_wrote",
        "rel-runtime",
        Some("rel-target"),
    );
}

/// An absolute stored value stays that path. A relative stored value
/// becomes `exe_layout_root` when that root is present, and that result
/// is absolute. These assertions expect the present root, so an empty
/// pair equals `exe_layout_root` here.
/// `a_missing_executable_keeps_a_relative_stored_path` in
/// `crates/ljos-cli/src/cwd_probe.rs` keeps the relative stored path
/// when `current_exe` fails.
#[test]
fn an_absolute_stored_target_is_that_path_a_relative_stored_target_is_the_absolute_layout_root_and_an_empty_pair_is_the_layout_root(
) {
    let runtime = std::env::var_os("CARGO_TARGET_DIR").filter(|dir| !dir.is_empty());
    let compiled = option_env!("CARGO_TARGET_DIR").filter(|dir| !dir.is_empty());
    let exe = std::env::current_exe().expect("`current_exe`");
    let layout = ljos_cli::exe_layout_root(&exe).expect("layout root");
    let got = ljos_cli::cargo_target_dir();
    let stored = runtime
        .as_deref()
        .or_else(|| compiled.map(std::ffi::OsStr::new));
    if let Some(raw) = stored {
        let path = Path::new(raw);
        if path.is_absolute() {
            assert_eq!(got, path, "{}", path.display());
        } else {
            assert_eq!(got, layout);
            assert!(got.is_absolute(), "{}", got.display());
        }
        return;
    }
    assert_eq!(got, layout);
}

/// A nested `--target-dir` of `target/nested` under a tagged `target/`
/// is `target/nested`. `target/nested/debug/deps/cwd_probe` and the
/// uplifted `target/nested/debug/ljos` both yield `target/nested`.
#[test]
fn a_nested_target_dir_under_a_tagged_parent_is_the_nested_directory() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    let nested = target.join("nested");
    write_cache_tag(&target);
    write_cache_tag(&nested);
    let deps = exe_at(&nested, &["debug", "deps", "cwd_probe"]);
    assert_written_dir(&deps, &nested);
    let uplifted = exe_at(&nested, &["debug", "ljos"]);
    assert_written_dir(&uplifted, &nested);
}

/// `target/untagged` is the directory this build wrote. `target/`
/// carries `CACHEDIR.TAG` from an earlier build.
/// `target/untagged/debug/deps/cwd_probe` and the uplifted
/// `target/untagged/debug/ljos` both yield `target/untagged`.
#[test]
fn a_preexisting_untagged_directory_is_that_directory() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    let untagged = target.join("untagged");
    write_cache_tag(&target);
    std::fs::create_dir_all(&untagged).unwrap();
    let deps = exe_at(&untagged, &["debug", "deps", "cwd_probe"]);
    assert_written_dir(&deps, &untagged);
    let uplifted = exe_at(&untagged, &["debug", "ljos"]);
    assert_written_dir(&uplifted, &untagged);
}

/// A `--target` build's layout root is `<target>/<triple>`.
/// `<triple>/debug/deps/cwd_probe` and the uplifted `<triple>/debug/ljos`
/// both yield `<triple>`.
#[test]
fn a_target_build_layout_root_is_the_triple_directory() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    let triple = target.join("x86_64-unknown-linux-gnu");
    write_cache_tag(&target);
    write_cache_tag(&triple);
    let deps = exe_at(&triple, &["debug", "deps", "cwd_probe"]);
    assert_written_dir(&deps, &triple);
    let uplifted = exe_at(&triple, &["debug", "ljos"]);
    assert_written_dir(&uplifted, &triple);
}

/// `--target` with `--target-dir` `target/nested` yields
/// `<dir>/nested/<triple>`. `<dir>/nested/<triple>/debug/deps/<bin>`
/// and `<dir>/nested/<triple>/debug/<bin>` both yield
/// `<dir>/nested/<triple>`.
#[test]
fn a_nested_target_dir_with_a_triple_yields_the_nested_triple() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("target");
    let nested = dir.join("nested");
    let triple = nested.join("x86_64-unknown-linux-gnu");
    write_cache_tag(&dir);
    write_cache_tag(&nested);
    write_cache_tag(&triple);
    let deps = exe_at(&triple, &["debug", "deps", "cwd_probe"]);
    assert_written_dir(&deps, &triple);
    let uplifted = exe_at(&triple, &["debug", "ljos"]);
    assert_written_dir(&uplifted, &triple);
}

/// A tag on the parent of `<target>` leaves the host layout at `<target>`.
/// `<target>/debug/deps/cwd_probe` and the uplifted `<target>/debug/ljos`
/// both yield `<target>`.
#[test]
fn a_host_layout_ignores_a_tag_above_the_target_directory() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    write_cache_tag(root.path());
    write_cache_tag(&target);
    let deps = exe_at(&target, &["debug", "deps", "cwd_probe"]);
    assert_written_dir(&deps, &target);
    let uplifted = exe_at(&target, &["debug", "ljos"]);
    assert_written_dir(&uplifted, &target);
}

/// A target spelled outside the temp roots, whose resolved path sits
/// inside one, uses the home cache when `HOME` is set and that cache
/// sits outside the temp roots.
///
/// `guard_base` classifies the path with `path_is_temp`, which resolves
/// the longest existing prefix. The spelling of this target matches none
/// of `/tmp`, `/var/tmp`, `/private/tmp`, or `/dev/shm`.
/// `real` is created under `/tmp`, a root `temp_roots` names on every
/// host. On macOS `/tmp` resolves to `/private/tmp`.
#[test]
fn a_linked_target_inside_a_temp_root_uses_the_home_cache() {
    let scratch = outside_scratch();
    let real = PathBuf::from("/tmp").join(format!("ljos-sopl-real-{}", std::process::id()));
    std::fs::create_dir_all(&real).unwrap();
    let _keep_real = RmDir(&real);
    let link = scratch.path().join("target-link");
    link_dir(&real, &link);
    let target = link.join("cargo-target");
    assert!(
        ljos_cli::bookkeep::path_is_temp(Some(&target)),
        "{}",
        target.display()
    );
    for root in ["/tmp", "/var/tmp", "/private/tmp", "/dev/shm"] {
        assert!(
            !target.starts_with(root),
            "{} starts with {root}",
            target.display()
        );
    }
    let home = scratch.path().join("home");
    assert!(
        !ljos_cli::bookkeep::path_is_temp(Some(&home)),
        "{}",
        home.display()
    );
    assert_eq!(
        guard_base(&target, Some(&home)),
        home.join(".cache/ljos-cwdleak-guard"),
        "`HOME` is set and the cache sits outside the temp roots"
    );
}

fn outside_scratch() -> tempfile::TempDir {
    static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tick = TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let prefix = format!(".ljos-sopl-{}-{nanos}-{tick}-", std::process::id());
    let mut bases = Vec::new();
    if let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) {
        bases.push(PathBuf::from(home));
    }
    bases.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for base in bases {
        if ljos_cli::bookkeep::path_is_temp(Some(&base)) {
            continue;
        }
        let Ok(dir) = tempfile::Builder::new().prefix(&prefix).tempdir_in(&base) else {
            continue;
        };
        if !ljos_cli::bookkeep::path_is_temp(Some(dir.path())) {
            return dir;
        }
    }
    panic!("no writable directory outside the temp roots");
}

fn strip_line_and_block_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            let mut depth = 1;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                    continue;
                }
                i += 1;
            }
            continue;
        }
        out.push(char::from(bytes[i]));
        i += 1;
    }
    out
}

struct RmDir<'a>(&'a Path);

impl Drop for RmDir<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0);
    }
}

fn ljos_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("ljos-"))
        .collect()
}

fn canon(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

fn read_trim(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn write_file(path: &Path, body: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(path, body).unwrap();
}

fn link_dir(target: &Path, path: &Path) {
    #[expect(
        clippy::disallowed_methods,
        reason = "links a directory that is not a git hook"
    )]
    std::os::unix::fs::symlink(target, path).unwrap();
}

const TRACKER_STUB: &str = r#"#!/bin/sh
root="$VISSUE_ROOT"
if [ -z "$root" ]; then root="$ISSUE_ROOT"; fi
printf '%s\n' "$root" > "$LJOS_MARK/root"
mkdir -p -- "$root/Software"
printf x > "$root/Software/landed"
printf '%s\n' 'demo-abcd  TODO  [#C]  a title'
"#;

/// A relative `TMPDIR` on a slow start keeps its bytes. The walk that
/// used to refuse it is gone, and the HUD runs.
#[test]
fn a_slow_relative_tmpdir_is_refused() {
    let seat = Seat::new();
    let (mark, _tmp) = scratch(&seat);
    let slow = canon(&seat.slow);
    std::fs::create_dir_all(slow.join("reltmp")).unwrap();
    let hud = seat.bin.join("ljos-hud");
    script(
        &seat.bin,
        "ljos-hud",
        "#!/bin/sh\nprintf '%s' \"$TMPDIR\" > \"$LJOS_MARK/which\"\nexit 0\n",
    );
    for value in [".", "reltmp"] {
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run(
            &slow,
            &["hud", "--foreground"],
            &[
                ("XDG_RUNTIME_DIR", ""),
                ("TMPDIR", value),
                ("LJOS_HUD_BIN", hud.to_str().unwrap()),
                ("LJOS_MARK", mark.to_str().unwrap()),
                ("LD_PRELOAD", seat.so.to_str().unwrap()),
                ("SLOW_EXACT", slow.to_str().unwrap()),
            ],
        );
        assert!(
            took < Duration::from_secs(4),
            "{value} took {took:?}: {}",
            text(&out)
        );
        assert!(out.status.success(), "{value}: {}", text(&out));
        assert!(
            !text(&out).contains("did not resolve"),
            "{value}: {}",
            text(&out)
        );
        assert_eq!(read_trim(&mark.join("which")), value, "{value}");
    }
}

/// A relative `LJOS_HUD_BIN` is resolved after the park. `./hud-rel` names
/// the start directory, not the parked directory, so that file is not run.
/// `--foreground` exits 127. `--hide` exits 0. The parked directory is
/// not left behind.
#[test]
fn a_slow_relative_hud_bin_is_refused() {
    let seat = Seat::new();
    let (mark, tmp) = scratch(&seat);
    script(
        &seat.slow,
        "hud-rel",
        "#!/bin/sh\nprintf FROM_START > \"$LJOS_MARK/which\"\nexit 0\n",
    );
    for args in [["hud", "--foreground"], ["hud", "--hide"]] {
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run(
            &seat.slow,
            &args,
            &[
                ("TMPDIR", tmp.to_str().unwrap()),
                ("LJOS_HUD_BIN", "./hud-rel"),
                ("LJOS_MARK", mark.to_str().unwrap()),
                ("LD_PRELOAD", seat.so.to_str().unwrap()),
                ("LJOS_SLOW_HIT", seat.hit.to_str().unwrap()),
            ],
        );
        assert!(
            took < Duration::from_secs(4),
            "{args:?} took {took:?}: {}",
            text(&out)
        );
        let want = if args[1] == "--hide" { 0 } else { 127 };
        assert_eq!(out.status.code(), Some(want), "{args:?}: {}", text(&out));
        assert!(
            !text(&out).contains("did not resolve"),
            "{args:?}: {}",
            text(&out)
        );
        assert!(out.stdout.is_empty(), "{args:?} stdout: {}", text(&out));
        assert!(!mark.join("which").is_file(), "{args:?} ran the hud");
        assert!(
            ljos_names(&tmp).is_empty(),
            "{args:?} left {:?}",
            ljos_names(&tmp)
        );
    }
}

/// `..` after a symlink is that symlink's parent. `ISSUE_ROOT` uses the
/// same walk as `VISSUE_ROOT`. The lexical path is a different directory.
#[test]
fn a_dotdot_tracker_follows_the_kernel() {
    let seat = Seat::new();
    let work = seat.dir.path().join("work");
    let elsewhere = seat.dir.path().join("elsewhere");
    let real = seat.dir.path().join("tracker");
    let decoy = work.join("tracker");
    let (mark, tmp) = scratch(&seat);
    for path in [
        &elsewhere,
        &real.join("Software"),
        &decoy.join("Software"),
        &work,
    ] {
        std::fs::create_dir_all(path).unwrap();
    }
    write_file(&real.join("vissue.toml"), "prefix = \"Software\"\n");
    write_file(&decoy.join("vissue.toml"), "prefix = \"Software\"\n");
    link_dir(&elsewhere, &work.join("via"));
    script(&seat.bin, "vissue", TRACKER_STUB);
    let (out, _) = seat.run(
        &work,
        &["file", "-p", "demo", "--top", "a title"],
        &[
            ("TMPDIR", tmp.to_str().unwrap()),
            ("LJOS_MARK", mark.to_str().unwrap()),
            ("VISSUE_ROOT", "via/../tracker"),
        ],
    );
    assert!(out.status.success(), "vissue root: {}", text(&out));
    assert_eq!(read_trim(&mark.join("root")), "via/../tracker");
    assert!(
        !real.join("Software/landed").exists(),
        "rewrote the root into the start directory"
    );
    assert!(
        !decoy.join("Software/landed").exists(),
        "wrote the lexical tracker"
    );
}

/// `missing/..` and `vartmp/..` keep their bytes. Neither create lands in
/// the start directory. The command is not refused.
#[test]
fn an_unresolvable_tmpdir_is_not_the_start_directory() {
    let seat = Seat::new();
    let work = seat.dir.path().join("work");
    let elsewhere = seat.dir.path().join("elsewhere");
    let (mark, _tmp) = scratch(&seat);
    std::fs::create_dir_all(elsewhere.join("child")).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    link_dir(&elsewhere.join("child"), &work.join("vartmp"));
    script(
        &seat.bin,
        "vissue",
        r#"#!/bin/sh
printf '%s\n' "$TMPDIR" > "$LJOS_MARK/tmp"
name="ljos-repro-marker-$$"
printf '%s\n' "$name" > "$LJOS_MARK/marker-name"
if [ -n "$TMPDIR" ]; then
  true 2>/dev/null > "$TMPDIR/$name" || :
fi
printf '%s\n' 'demo-abcd  TODO  [#C]  a title'
"#,
    );
    let args = ["file", "-p", "demo", "--top", "a title"];
    let base = [
        ("XDG_RUNTIME_DIR", ""),
        ("LJOS_MARK", mark.to_str().unwrap()),
    ];
    for value in ["missing/..", "vartmp/.."] {
        let (out, _) = seat.run(&work, &args, &[base[0], base[1], ("TMPDIR", value)]);
        assert!(
            ljos_names(&work).is_empty(),
            "{value} left {:?}",
            ljos_names(&work)
        );
        assert!(out.status.success(), "{value}: {}", text(&out));
        assert!(
            !text(&out).contains("did not resolve"),
            "{value}: {}",
            text(&out)
        );
        assert_eq!(read_trim(&mark.join("tmp")), value, "{value}");
        let marker = read_trim(&mark.join("marker-name"));
        assert!(
            !work.join(&marker).is_file(),
            "{value} wrote the start directory"
        );
    }
}

/// `VISSUE_ROOT=missing/..` and `ISSUE_ROOT=missing/..` are not the start
/// directory, so `file` does not write a tracker there.
#[test]
fn an_unresolvable_root_is_not_the_start_directory() {
    let seat = Seat::new();
    let work = seat.dir.path().join("work");
    let (mark, tmp) = scratch(&seat);
    std::fs::create_dir_all(&work).unwrap();
    script(&seat.bin, "vissue", TRACKER_STUB);
    let leaked = work.join("Software/leaked.org");
    let args = ["file", "-p", "demo", "--top", "a title"];
    let tmp_s = tmp.to_str().unwrap();
    let mark_s = mark.to_str().unwrap();
    for (key, extra) in [
        (
            "VISSUE_ROOT",
            vec![
                ("TMPDIR", tmp_s),
                ("VISSUE_ROOT", "missing/.."),
                ("LJOS_MARK", mark_s),
            ],
        ),
        (
            "ISSUE_ROOT",
            vec![
                ("TMPDIR", tmp_s),
                ("VISSUE_ROOT", ""),
                ("ISSUE_ROOT", "missing/.."),
                ("LJOS_MARK", mark_s),
            ],
        ),
    ] {
        let (out, _) = seat.run(&work, &args, &extra);
        assert!(out.status.success(), "{key}: {}", text(&out));
        assert!(
            !text(&out).contains("did not resolve"),
            "{key}: {}",
            text(&out)
        );
        assert_eq!(read_trim(&mark.join("root")), "missing/..", "{key}");
        assert!(
            !leaked.exists() && !work.join("Software/landed").exists(),
            "{key} wrote the start directory"
        );
    }
}

/// An absolute program inside a slow start directory is stated before the
/// park, so `hud --hide` and `hud --foreground` run it. A tracker root
/// whose last component is missing is that parent plus the new name.
/// `file -p` and `note` both use that walk. A parent that is not there is
/// still refused. An absolute missing root is left for vissue.
#[test]
fn an_absolute_program_and_a_missing_root_resolve_before_the_park() {
    let seat = Seat::new();
    let (mark, tmp) = scratch(&seat);
    let slow = canon(&seat.slow);
    script(
        &slow,
        "hud-abs",
        "#!/bin/sh\nprintf '%s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
    );
    let mark_s = mark.to_str().unwrap();
    let tmp_s = tmp.to_str().unwrap();
    let bin = slow.join("hud-abs");
    for flag in ["--hide", "--foreground"] {
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run(
            &slow,
            &["hud", flag],
            &[
                ("TMPDIR", tmp_s),
                ("LJOS_HUD_BIN", bin.to_str().unwrap()),
                ("LJOS_MARK", mark_s),
                ("LD_PRELOAD", seat.so.to_str().unwrap()),
                ("SLOW_EXACT", slow.to_str().unwrap()),
            ],
        );
        assert!(
            took < Duration::from_secs(4) && out.status.success(),
            "{flag} {took:?}: {}",
            text(&out)
        );
        assert_eq!(
            read_trim(&mark.join("which")),
            flag,
            "{flag} did not run: {}",
            text(&out)
        );
    }

    let work = seat.dir.path().join("work");
    std::fs::create_dir_all(work.join("parent")).unwrap();
    script(&seat.bin, "vissue", TRACKER_STUB);
    let abs = work.join("abs-missing");
    let file_args = ["file", "-p", "demo", "--top", "a title"];
    let check = |key: &str, value: &str, absolute: bool, args: &[&str]| {
        let expect = if Path::new(value).is_absolute() {
            PathBuf::from(value)
        } else {
            work.join(value)
        };
        let _ = std::fs::remove_dir_all(expect.join("Software"));
        let _ = std::fs::remove_file(mark.join("root"));
        let mut extra = vec![("TMPDIR", tmp_s), ("LJOS_MARK", mark_s), (key, value)];
        if key == "ISSUE_ROOT" {
            extra.insert(0, ("VISSUE_ROOT", ""));
        }
        let (out, _) = seat.run(&work, args, &extra);
        assert!(out.status.success(), "{key}={value}: {}", text(&out));
        assert!(
            !text(&out).contains("did not resolve"),
            "{key}={value}: {}",
            text(&out)
        );
        if absolute {
            assert!(
                expect.join("Software/landed").is_file(),
                "{key}={value} did not land"
            );
            assert!(
                !work.join("Software/landed").exists(),
                "{key}={value} wrote the start directory"
            );
        } else {
            assert_eq!(read_trim(&mark.join("root")), value, "{key}={value}");
            assert!(
                !expect.join("Software/landed").exists(),
                "{key}={value} landed in the start directory"
            );
        }
    };
    // A row filter runs those rows. This prefix locks the same bytes,
    // so it stays out of a filtered run and cannot hide a row failure.
    if std::env::var("LJOS_PROBE_ROW").is_err() {
        for (key, value) in [
            ("VISSUE_ROOT", "brand-new"),
            ("VISSUE_ROOT", "parent/newchild"),
            ("ISSUE_ROOT", "issue-new"),
            ("VISSUE_ROOT", "have/not-yet"),
        ] {
            check(key, value, false, &file_args);
        }
        check("VISSUE_ROOT", abs.to_str().unwrap(), true, &file_args);
        let (note, _) = seat.run(
            &work,
            &["note", "demo-1", "a note"],
            &[
                ("TMPDIR", tmp_s),
                ("VISSUE_ROOT", "note-new"),
                ("LJOS_MARK", mark_s),
            ],
        );
        assert!(note.status.success(), "note: {}", text(&note));
        assert!(
            !text(&note).contains("did not resolve"),
            "note: {}",
            text(&note)
        );
        assert_eq!(read_trim(&mark.join("root")), "note-new");
        assert!(
            !work.join("note-new/Software/landed").is_file(),
            "note wrote the start directory: {}",
            text(&note)
        );
    }

    // One row per parked-start miss: a missing tracker leaf, a HUD on
    // PATH, the sibling HUD, a HUD path with a trailing space, and a PATH
    // stat that never answers.
    let neutral = seat.dir.path().join("exe");
    std::fs::create_dir_all(&neutral).unwrap();
    let copied = neutral.join("ljos");
    ljos_cli::copy_executable(Path::new(env!("CARGO_BIN_EXE_ljos")), &copied).unwrap();
    let beside = slow.join("ljos");
    ljos_cli::copy_executable(Path::new(env!("CARGO_BIN_EXE_ljos")), &beside).unwrap();
    script(
        &slow,
        "ljos-hud",
        "#!/bin/sh\nprintf '%s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
    );
    let slow_s = slow.to_str().unwrap();
    let so_s = seat.so.to_str().unwrap();
    let path_in = format!("{slow_s}:/usr/bin:/bin");
    let spaced = format!("{slow_s}/hud-abs ");
    let mut missed = Vec::new();
    for row in [
        "missing-root",
        "path-hud",
        "sibling-hud",
        "hud-space",
        "path-hang",
        "link-root",
        "path-out",
        "hud-hang",
        "hud-late",
        "path-rel",
        "sib-fifo",
        "hud-bytes",
        "issue-wins",
        "split-flag",
        "late-hud",
        "sib-hang",
        "hud-serve",
        "link-dotdot",
        "path-dot",
        "path-empty",
        "path-bin",
        "path-up",
        "path-budget",
        "same-bin",
        "stat-wait",
        "path-unset",
        "empty-mode",
        "same-answer",
        "bare-hud",
        "bare-space",
        "empty-two",
        "bare-absent",
        "bare-trail",
        "bare-unset",
        "bare-park",
        "bare-park-unset",
        "sib-real",
        "abs-real",
        "sym-hud",
        "sym-path",
        "pad-env",
        "hud-cwd",
        "env-bytes",
        "bare-argv",
        "second-stat",
        "bad-interp",
    ] {
        if let Ok(only) = std::env::var("LJOS_PROBE_ROW") {
            if !only.split(',').any(|one| one == row) {
                continue;
            }
        }
        let _ = std::fs::remove_file(mark.join("which"));
        let err = match row {
            "missing-root" => {
                let root = slow.join("brand-new");
                let _ = std::fs::remove_dir_all(&root);
                let (out, took) = seat.run(
                    &slow,
                    &["file", "-p", "demo", "--top", "a title"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("VISSUE_ROOT", "brand-new"),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", slow_s),
                    ],
                );
                let said = String::from_utf8_lossy(&out.stdout);
                parked_ok(
                    took < Duration::from_secs(4)
                        && out.status.success()
                        && !text(&out).contains("did not resolve")
                        && !root.join("Software/landed").is_file(),
                    said.contains("demo-abcd"),
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "path-hud" | "sibling-hud" | "hud-space" => {
                let program = if row == "sibling-hud" {
                    &beside
                } else {
                    &copied
                };
                let (out, took) = seat.run_at(
                    program,
                    &slow,
                    &["hud", "--foreground"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", slow_s),
                        (
                            "PATH",
                            if row == "path-hud" {
                                path_in.as_str()
                            } else {
                                "/usr/bin:/bin"
                            },
                        ),
                        (
                            "LJOS_HUD_BIN",
                            if row == "hud-space" {
                                spaced.as_str()
                            } else {
                                ""
                            },
                        ),
                    ],
                );
                parked_ok(
                    took < Duration::from_secs(4) && out.status.success(),
                    read_trim(&mark.join("which")) == "--foreground",
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "path-hang" => {
                // A PATH entry under the parked start directory that does
                // not answer is skipped. The later entry runs. The command
                // does not exit 1.
                let later = seat.dir.path().join("hang-later");
                std::fs::create_dir_all(&later).unwrap();
                script(
                    &later,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'later %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{slow_s}:{}:/usr/bin:/bin", later.display());
                both_flags(
                    &seat,
                    &copied,
                    &slow,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "later",
                    Duration::from_secs(4),
                )
            }
            "link-root" => {
                let real = seat.dir.path().join("real");
                let link = seat.dir.path().join("via-link");
                std::fs::create_dir_all(&real).unwrap();
                if !link.exists() {
                    link_dir(&real, &link);
                }
                let spelling = link.join("leaf-abs");
                let landed = real.join("leaf-abs/Software/landed");
                let _ = std::fs::remove_dir_all(real.join("leaf-abs"));
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    seat.run(
                        &real,
                        &["file", "-p", "demo", "--top", "a title"],
                        &[
                            ("TMPDIR", tmp_s),
                            ("VISSUE_ROOT", spelling.to_str().unwrap()),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", "/no/such/stat"),
                        ],
                    )
                }));
                let Ok((out, took)) = caught else {
                    missed.push(format!("{row}: still running"));
                    continue;
                };
                parked_ok(
                    took < Duration::from_secs(4) && out.status.success() && landed.is_file(),
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "path-out" => {
                let hang = seat.dir.path().join("hangout");
                std::fs::create_dir_all(&hang).unwrap();
                script(&hang, "ljos-hud", "#!/bin/sh\nexit 0\n");
                let hang_hud = hang.join("ljos-hud");
                let path = format!("{}:{}:/usr/bin:/bin", hang.display(), seat.bin.display());
                let landed = seat.tracker.join("Software/landed");
                let _ = std::fs::remove_file(&landed);
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    seat.run_at(
                        &copied,
                        &work,
                        &["file", "-p", "demo", "--top", "a title"],
                        &[
                            ("TMPDIR", tmp_s),
                            ("VISSUE_ROOT", seat.tracker.to_str().unwrap()),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", hang_hud.to_str().unwrap()),
                            ("PATH", path.as_str()),
                            ("LJOS_HUD_BIN", ""),
                        ],
                    )
                }));
                let Ok((out, took)) = caught else {
                    missed.push(format!("{row}: still running"));
                    continue;
                };
                parked_ok(
                    took < Duration::from_secs(4) && out.status.success() && landed.is_file(),
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "hud-hang" => {
                let hang = seat.dir.path().join("hudhang");
                let good = seat.dir.path().join("hudgood");
                let fast = seat.dir.path().join("fasthud");
                std::fs::create_dir_all(&hang).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                std::fs::create_dir_all(&fast).unwrap();
                script(
                    &hang,
                    "ljos-hud",
                    "#!/bin/sh\nprintf hung > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf ran > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:{}:/usr/bin:/bin", hang.display(), good.display());
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    seat.run_at(
                        &copied,
                        &fast,
                        &["hud", "--foreground"],
                        &[
                            ("TMPDIR", tmp_s),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", hang.join("ljos-hud").to_str().unwrap()),
                            ("PATH", path.as_str()),
                            ("LJOS_HUD_BIN", ""),
                            ("VISSUE_ROOT", ""),
                        ],
                    )
                }));
                let Ok((out, took)) = caught else {
                    missed.push(format!("{row}: still running"));
                    continue;
                };
                parked_ok(
                    took < Duration::from_secs(4)
                        && out.status.success()
                        && read_trim(&mark.join("which")) == "ran",
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "hud-late" => {
                let late = work.join("fast-hud");
                script(
                    &work,
                    "fast-hud",
                    "#!/bin/sh\nprintf late > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let landed = seat.tracker.join("Software/landed");
                let _ = std::fs::remove_file(&landed);
                let (out, took) = seat.run(
                    &work,
                    &["file", "-p", "demo", "--top", "a title"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("VISSUE_ROOT", seat.tracker.to_str().unwrap()),
                        ("LJOS_HUD_BIN", late.to_str().unwrap()),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_THREAD_MS", "800"),
                    ],
                );
                parked_ok(
                    took < Duration::from_secs(4)
                        && out.status.success()
                        && landed.is_file()
                        && !text(&out).contains("did not resolve"),
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "path-rel" => {
                let outside = seat.dir.path().join("outside");
                std::fs::create_dir_all(&outside).unwrap();
                std::fs::create_dir_all(slow.join("bin")).unwrap();
                script(
                    &slow,
                    "ljos-hud",
                    "#!/bin/sh\nprintf start > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &slow.join("bin"),
                    "ljos-hud",
                    "#!/bin/sh\nprintf relbin > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &outside,
                    "ljos-hud",
                    "#!/bin/sh\nprintf outside > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let outside_path = format!("{}:/usr/bin:/bin", outside.display());
                let mut bad = None;
                for (label, path) in [
                    ("dot", format!(".:{outside_path}")),
                    ("empty", format!(":{outside_path}")),
                    ("bin", format!("bin:{outside_path}")),
                ] {
                    let _ = std::fs::remove_file(mark.join("which"));
                    let (out, took) = seat.run_at(
                        &copied,
                        &slow,
                        &["hud", "--foreground"],
                        &[
                            ("TMPDIR", tmp_s),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", slow_s),
                            ("PATH", path.as_str()),
                            ("LJOS_HUD_BIN", ""),
                            ("VISSUE_ROOT", ""),
                        ],
                    );
                    if !(took < Duration::from_secs(4)
                        && out.status.success()
                        && read_trim(&mark.join("which")) == "outside")
                    {
                        bad = Some(format!(
                            "{label} {took:?} marker {:?}: {}",
                            read_trim(&mark.join("which")),
                            text(&out)
                        ));
                        break;
                    }
                }
                match bad {
                    Some(why) => Err(format!("{row} {why}")),
                    None => Ok(()),
                }
            }
            "sib-fifo" => {
                let outside = seat.dir.path().join("outside");
                std::fs::create_dir_all(&outside).unwrap();
                script(
                    &outside,
                    "ljos-hud",
                    "#!/bin/sh\nprintf outside > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let fifo = slow.join("ljos-hud");
                let _ = std::fs::remove_file(&fifo);
                #[expect(
                    clippy::disallowed_methods,
                    reason = "starts a program outside git hook code"
                )]
                let made = Command::new("mkfifo").arg(&fifo).output().unwrap();
                assert!(made.status.success(), "mkfifo");
                let path = format!("{}:/usr/bin:/bin", outside.display());
                let (out, took) = seat.run_at(
                    &beside,
                    &slow,
                    &["hud", "--foreground"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", slow_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                );
                parked_ok(
                    took < Duration::from_secs(4)
                        && out.status.success()
                        && read_trim(&mark.join("which")) == "outside",
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "hud-bytes" => {
                let spaced = slow.join("plain ");
                script(
                    &slow,
                    "plain",
                    "#!/bin/sh\nprintf 'PLAIN\\n%s' \"$LJOS_HUD_BIN\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &slow,
                    "plain ",
                    "#!/bin/sh\nprintf SPACED > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let _ = std::fs::remove_file(mark.join("which"));
                let (out, took) = seat.run_at(
                    &copied,
                    &slow,
                    &["hud", "--foreground"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", slow_s),
                        ("PATH", "/usr/bin:/bin"),
                        ("LJOS_HUD_BIN", spaced.to_str().unwrap()),
                        ("VISSUE_ROOT", ""),
                    ],
                );
                let body = std::fs::read_to_string(mark.join("which")).unwrap_or_default();
                let want = format!("PLAIN\n{}", spaced.display());
                let hud_ok = took < Duration::from_secs(4) && out.status.success() && body == want;
                let spaced_root = slow.join("rname ");
                let plain_root = slow.join("rname");
                std::fs::create_dir_all(&spaced_root).unwrap();
                std::fs::create_dir_all(&plain_root).unwrap();
                let _ = std::fs::remove_dir_all(spaced_root.join("Software"));
                let _ = std::fs::remove_dir_all(plain_root.join("Software"));
                let (root_out, root_took) = seat.run(
                    &slow,
                    &["file", "-p", "demo", "--top", "a title"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("VISSUE_ROOT", "rname "),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", slow_s),
                    ],
                );
                // A trailing space is not trimmed and not joined onto the
                // start directory. Base leaves `rname `, so neither the
                // spaced directory nor the trimmed name is that root.
                let root_ok = root_took < Duration::from_secs(4)
                    && root_out.status.success()
                    && !spaced_root.join("Software/landed").exists()
                    && !plain_root.join("Software/landed").exists();
                parked_ok(
                    hud_ok && root_ok,
                    true,
                    &format!(
                        "{row} hud {took:?} body {body:?}: {} root {root_took:?}: {}",
                        text(&out),
                        text(&root_out)
                    ),
                )
            }
            "issue-wins" => {
                script(
                    &seat.bin,
                    "vissue",
                    r#"#!/bin/sh
root="$ISSUE_ROOT"
if [ -z "$root" ]; then root="$VISSUE_ROOT"; fi
printf '%s\n' "$root" > "$LJOS_MARK/root"
/bin/mkdir -p -- "$root/Software"
printf x > "$root/Software/landed"
printf '%s\n' 'demo-abcd  TODO  [#C]  a title'
"#,
                );
                let issue = seat.dir.path().join("issue-tracker");
                std::fs::create_dir_all(issue.join("Software")).unwrap();
                write_file(&issue.join("vissue.toml"), "prefix = \"Software\"\n");
                let landed = issue.join("Software/landed");
                let _ = std::fs::remove_file(&landed);
                let (out, took) = seat.run(
                    &work,
                    &["file", "-p", "demo", "--top", "a title"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("VISSUE_ROOT", "missing/not-yet"),
                        ("ISSUE_ROOT", issue.to_str().unwrap()),
                        ("LJOS_MARK", mark_s),
                    ],
                );
                parked_ok(
                    took < Duration::from_secs(4)
                        && out.status.success()
                        && landed.is_file()
                        && !work.join("missing").exists(),
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "split-flag" => {
                let dir = seat.dir.path().join("split");
                let good = seat.dir.path().join("split-good");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                let program = dir.join("ljos");
                ljos_cli::copy_executable(Path::new(env!("CARGO_BIN_EXE_ljos")), &program).unwrap();
                script(
                    &dir,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'SIB %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'GOOD %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let once = canon(&dir.join("ljos-hud"));
                let path = format!("{}:/usr/bin:/bin", good.display());
                both_flags(
                    &seat,
                    &program,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_ONCE", once.to_str().unwrap()),
                        ("SLOW_EXACT", "/no/such/stat"),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                )
            }
            "late-hud" => {
                // The budget starts when the stat starts. A worker that has
                // not entered the stat is waited for, and both flags run
                // the file.
                let good = seat.dir.path().join("late-good");
                let dir = seat.dir.path().join("late-cwd");
                std::fs::create_dir_all(&good).unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'GOOD %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                both_flags(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_THREAD_MS", "800"),
                        ("SLOW_EXACT", "/no/such/stat"),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                )
            }
            "sib-hang" => {
                let later = seat.dir.path().join("sib-later");
                std::fs::create_dir_all(&later).unwrap();
                script(
                    &later,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'later %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", later.display());
                both_flags(
                    &seat,
                    &beside,
                    &slow,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "later",
                    Duration::from_secs(4),
                )
            }
            "hud-serve" => {
                let hung = slow.join("fast-hud");
                script(
                    &slow,
                    "fast-hud",
                    "#!/bin/sh\nprintf hung > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &slow,
                    "ljos-hud",
                    "#!/bin/sh\nprintf path > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path_hud = slow.join("ljos-hud");
                let landed = seat.tracker.join("Software/landed");
                let vissue_path = format!("{}:/usr/bin:/bin", seat.bin.display());
                let serve = |args: &[&str], extra_path: Option<&str>| {
                    let _ = std::fs::remove_file(&landed);
                    let _ = std::fs::remove_file(mark.join("which"));
                    let path = extra_path.unwrap_or(vissue_path.as_str());
                    let (hud, exact) = if extra_path.is_some() {
                        ("", path_hud.to_str().unwrap())
                    } else {
                        (hung.to_str().unwrap(), hung.to_str().unwrap())
                    };
                    let (out, took) = seat.run(
                        &slow,
                        args,
                        &[
                            ("TMPDIR", tmp_s),
                            ("VISSUE_ROOT", seat.tracker.to_str().unwrap()),
                            ("LJOS_HUD_BIN", hud),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", exact),
                            ("PATH", path),
                        ],
                    );
                    (out, took)
                };
                let (file_out, file_took) =
                    serve(&["file", "-p", "demo", "--top", "a title"], None);
                let file_ok = file_took < Duration::from_secs(4)
                    && file_out.status.success()
                    && landed.is_file()
                    && !text(&file_out).contains("did not resolve");
                let (note_out, note_took) = serve(&["note", "demo-1", "a note"], None);
                let note_ok = note_took < Duration::from_secs(4)
                    && note_out.status.success()
                    && landed.is_file()
                    && !text(&note_out).contains("did not resolve");
                let path = format!("{slow_s}:{}:/usr/bin:/bin", seat.bin.display());
                let (path_out, path_took) = serve(
                    &["file", "-p", "demo", "--top", "a title"],
                    Some(path.as_str()),
                );
                let path_ok = path_took < Duration::from_secs(4)
                    && path_out.status.success()
                    && landed.is_file()
                    && !text(&path_out).contains("did not resolve");
                parked_ok(
                    file_ok && note_ok && path_ok,
                    true,
                    &format!(
                        "{row} file {file_took:?}: {} note {note_took:?}: {} path {path_took:?}: {}",
                        text(&file_out),
                        text(&note_out),
                        text(&path_out)
                    ),
                )
            }
            "link-dotdot" => {
                let start = seat.dir.path().join("dotstart");
                let outside = seat.dir.path().join("vendor-target");
                let link = seat.dir.path().join("dotlink");
                std::fs::create_dir_all(&start).unwrap();
                std::fs::create_dir_all(&outside).unwrap();
                if !link.exists() {
                    link_dir(&start, &link);
                }
                let vendor = start.join("vendor");
                if !vendor.exists() {
                    link_dir(&outside, &vendor);
                }
                let spelling = PathBuf::from(format!("{}/vendor/../tracker", link.display()));
                let lexical = start.join("tracker");
                let _ = std::fs::remove_dir_all(&lexical);
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    seat.run(
                        &start,
                        &["file", "-p", "demo", "--top", "a title"],
                        &[
                            ("TMPDIR", tmp_s),
                            ("VISSUE_ROOT", spelling.to_str().unwrap()),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", "/no/such/stat"),
                        ],
                    )
                }));
                let guessed = lexical.join("Software/landed").is_file() || lexical.exists();
                match caught {
                    Err(_) => parked_ok(!guessed, true, "link-dotdot guessed while hanging"),
                    Ok((out, took)) => parked_ok(
                        !guessed,
                        true,
                        &format!("{row} {took:?} guessed={guessed}: {}", text(&out)),
                    ),
                }
            }
            "path-dot" | "path-empty" | "path-bin" => {
                let fast = seat.dir.path().join("fastroot");
                let abs = seat.dir.path().join("abs-hud");
                std::fs::create_dir_all(fast.join("bin")).unwrap();
                std::fs::create_dir_all(&abs).unwrap();
                script(
                    &fast,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'start %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &fast.join("bin"),
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'relbin %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &abs,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'abs %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let abs_path = format!("{}:/usr/bin:/bin", abs.display());
                let (label, path) = match row {
                    "path-dot" => ("start", format!(".:{abs_path}")),
                    "path-empty" => ("start", format!(":{abs_path}")),
                    "path-bin" => ("relbin", format!("bin:{abs_path}")),
                    _ => unreachable!(),
                };
                both_flags(
                    &seat,
                    &copied,
                    &fast,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    label,
                    Duration::from_secs(4),
                )
            }
            "path-up" => {
                let nest = seat.dir.path().join("park-nest");
                let rel = seat.dir.path().join("rel-hud");
                let abs = seat.dir.path().join("up-abs");
                std::fs::create_dir_all(&nest).unwrap();
                std::fs::create_dir_all(&rel).unwrap();
                std::fs::create_dir_all(&abs).unwrap();
                script(
                    &rel,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'rel %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &abs,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'abs %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let nest_s = nest.to_str().unwrap();
                let with_abs = format!("../../rel-hud:{}:/usr/bin:/bin", abs.display());
                let only = "../../rel-hud:/usr/bin:/bin".to_string();
                let mut bad = None;
                for path in [&with_abs, &only] {
                    let err = both_flags(
                        &seat,
                        &copied,
                        &slow,
                        &[
                            ("TMPDIR", nest_s),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", slow_s),
                            ("PATH", path.as_str()),
                            ("LJOS_HUD_BIN", ""),
                            ("VISSUE_ROOT", ""),
                        ],
                        "rel",
                        Duration::from_secs(4),
                    );
                    if let Err(why) = err {
                        bad = Some(why);
                        break;
                    }
                }
                match bad {
                    Some(why) => Err(format!("{row} {why}")),
                    None => Ok(()),
                }
            }
            "path-budget" => {
                // Three hung PATH entries share nothing with this command.
                // Base does not stat them while filing, so the run stays
                // inside one probe budget and still writes the tracker.
                let cwd = seat.dir.path().join("budget-cwd");
                std::fs::create_dir_all(&cwd).unwrap();
                let mut path = format!("{}:", seat.bin.display());
                for index in 1..=3 {
                    let dir = seat.dir.path().join(format!("ljos-slow-cwd-h{index}"));
                    std::fs::create_dir_all(&dir).unwrap();
                    script(
                        &dir,
                        "ljos-hud",
                        "#!/bin/sh\nprintf 'hung %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                    );
                    path.push_str(dir.to_str().unwrap());
                    path.push(':');
                }
                path.push_str("/usr/bin:/bin");
                let landed = seat.tracker.join("Software/landed");
                let _ = std::fs::remove_file(&landed);
                let (out, took) = seat.run(
                    &cwd,
                    &["file", "-p", "demo", "--top", "a title"],
                    &[
                        ("TMPDIR", tmp_s),
                        ("VISSUE_ROOT", seat.tracker.to_str().unwrap()),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                    ],
                );
                parked_ok(
                    took < Duration::from_millis(500)
                        && out.status.success()
                        && landed.is_file()
                        && !text(&out).contains("did not resolve")
                        && !mark.join("which").is_file(),
                    true,
                    &format!("{row} {took:?}: {}", text(&out)),
                )
            }
            "same-bin" => {
                // `--hide` and `--foreground` name the same program when an
                // earlier stat overruns, when the worker is late, and when
                // a sibling under the start directory does not answer.
                let mut bad = None;
                for earlier in ["split-flag", "late-hud", "sib-hang"] {
                    let err = match earlier {
                        "split-flag" => {
                            let dir = seat.dir.path().join("split");
                            let good = seat.dir.path().join("split-good");
                            let program = dir.join("ljos");
                            let once = canon(&dir.join("ljos-hud"));
                            let path = format!("{}:/usr/bin:/bin", good.display());
                            both_flags(
                                &seat,
                                &program,
                                &dir,
                                &[
                                    ("TMPDIR", tmp_s),
                                    ("LJOS_MARK", mark_s),
                                    ("LD_PRELOAD", so_s),
                                    ("SLOW_ONCE", once.to_str().unwrap()),
                                    ("SLOW_EXACT", "/no/such/stat"),
                                    ("PATH", path.as_str()),
                                    ("LJOS_HUD_BIN", ""),
                                    ("VISSUE_ROOT", ""),
                                ],
                                "GOOD",
                                Duration::from_secs(4),
                            )
                        }
                        "late-hud" => {
                            let good = seat.dir.path().join("late-good");
                            let dir = seat.dir.path().join("late-cwd");
                            let path = format!("{}:/usr/bin:/bin", good.display());
                            both_flags(
                                &seat,
                                &copied,
                                &dir,
                                &[
                                    ("TMPDIR", tmp_s),
                                    ("LJOS_MARK", mark_s),
                                    ("LD_PRELOAD", so_s),
                                    ("SLOW_THREAD_MS", "800"),
                                    ("SLOW_EXACT", "/no/such/stat"),
                                    ("PATH", path.as_str()),
                                    ("LJOS_HUD_BIN", ""),
                                    ("VISSUE_ROOT", ""),
                                ],
                                "GOOD",
                                Duration::from_secs(4),
                            )
                        }
                        "sib-hang" => {
                            let later = seat.dir.path().join("sib-later");
                            let path = format!("{}:/usr/bin:/bin", later.display());
                            both_flags(
                                &seat,
                                &beside,
                                &slow,
                                &[
                                    ("TMPDIR", tmp_s),
                                    ("LJOS_MARK", mark_s),
                                    ("LD_PRELOAD", so_s),
                                    ("PATH", path.as_str()),
                                    ("LJOS_HUD_BIN", ""),
                                    ("VISSUE_ROOT", ""),
                                ],
                                "later",
                                Duration::from_secs(4),
                            )
                        }
                        _ => unreachable!(),
                    };
                    if let Err(why) = err {
                        bad = Some(format!("{earlier}: {why}"));
                        break;
                    }
                }
                match bad {
                    Some(why) => Err(format!("{row} {why}")),
                    None => Ok(()),
                }
            }
            "stat-wait" => {
                // A worker that has not entered the stat is not a missing
                // program. The budget starts when the stat starts. Both
                // flags run that file, from PATH and from LJOS_HUD_BIN.
                let good = seat.dir.path().join("wait-good");
                let dir = seat.dir.path().join("wait-cwd");
                std::fs::create_dir_all(&good).unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'GOOD %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                let hud = good.join("ljos-hud");
                let path_ok = both_flags(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_THREAD_MS", "800"),
                        ("SLOW_EXACT", "/no/such/stat"),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                );
                let bin_ok = both_flags(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_THREAD_MS", "800"),
                        ("SLOW_EXACT", "/no/such/stat"),
                        ("PATH", "/usr/bin:/bin"),
                        ("LJOS_HUD_BIN", hud.to_str().unwrap()),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                );
                match (path_ok, bin_ok) {
                    (Ok(()), Ok(())) => Ok(()),
                    (Err(why), _) => Err(format!("{row} path {why}")),
                    (_, Err(why)) => Err(format!("{row} bin {why}")),
                }
            }
            "path-unset" => {
                // An unset PATH is not the working directory. An empty
                // PATH is that directory, and both flags run its program.
                let dir = seat.dir.path().join("unset-cwd");
                std::fs::create_dir_all(&dir).unwrap();
                script(
                    &dir,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'start %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let missed = one_budget_miss(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", ""),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                );
                let empty = both_flags(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", "\u{1}"),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "start",
                    Duration::from_secs(4),
                );
                match (missed, empty) {
                    (Ok(()), Ok(())) => Ok(()),
                    (Err(why), _) => Err(format!("{row} unset {why}")),
                    (_, Err(why)) => Err(format!("{row} empty {why}")),
                }
            }
            "empty-mode" => {
                // An empty PATH component that names a mode 644 file is
                // not the program. A later executable is. A slash path
                // that names a mode 644 file is still the one exec runs.
                let bare = seat.dir.path().join("bare644");
                let later = seat.dir.path().join("bare-later");
                let slash = seat.dir.path().join("slash644");
                let slash_later = seat.dir.path().join("slash-later");
                std::fs::create_dir_all(&bare).unwrap();
                std::fs::create_dir_all(&later).unwrap();
                std::fs::create_dir_all(slash.join("bin")).unwrap();
                std::fs::create_dir_all(&slash_later).unwrap();
                script(
                    &bare,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'dot644 %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&bare.join("ljos-hud"), 0o644);
                script(
                    &later,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'later %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &slash.join("bin"),
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'blocked %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&slash.join("bin/ljos-hud"), 0o644);
                script(
                    &slash_later,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'slashlater %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let bare_path = format!(":{}:/usr/bin:/bin", later.display());
                let slash_path = format!("bin:{}:/usr/bin:/bin", slash_later.display());
                let ran = both_flags(
                    &seat,
                    &copied,
                    &bare,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", bare_path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "later",
                    Duration::from_secs(4),
                );
                let denied = exec_denied(
                    &seat,
                    &copied,
                    &slash,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", slash_path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                );
                match (ran, denied) {
                    (Ok(()), Ok(())) => Ok(()),
                    (Err(why), _) => Err(format!("{row} bare {why}")),
                    (_, Err(why)) => Err(format!("{row} slash {why}")),
                }
            }
            "same-answer" => {
                // `--hide` and `--foreground` name the same program when
                // the worker has not yet entered the stat, when PATH is
                // unset, and when an empty component names a mode 644 file.
                let good = seat.dir.path().join("wait-good");
                let dir = seat.dir.path().join("wait-cwd");
                let path = format!("{}:/usr/bin:/bin", good.display());
                let hud = good.join("ljos-hud");
                let waited = both_flags(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_THREAD_MS", "800"),
                        ("SLOW_EXACT", "/no/such/stat"),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                );
                let waited_bin = both_flags(
                    &seat,
                    &copied,
                    &dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_THREAD_MS", "800"),
                        ("SLOW_EXACT", "/no/such/stat"),
                        ("PATH", "/usr/bin:/bin"),
                        ("LJOS_HUD_BIN", hud.to_str().unwrap()),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                );
                let unset_dir = seat.dir.path().join("unset-cwd");
                let unset = one_budget_miss(
                    &seat,
                    &copied,
                    &unset_dir,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", ""),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                );
                let bare = seat.dir.path().join("bare644");
                let later = seat.dir.path().join("bare-later");
                let bare_path = format!(":{}:/usr/bin:/bin", later.display());
                let mode = both_flags(
                    &seat,
                    &copied,
                    &bare,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", bare_path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "later",
                    Duration::from_secs(4),
                );
                match (waited, waited_bin, unset, mode) {
                    (Ok(()), Ok(()), Ok(()), Ok(())) => Ok(()),
                    (Err(why), _, _, _) => Err(format!("{row} wait {why}")),
                    (_, Err(why), _, _) => Err(format!("{row} bin {why}")),
                    (_, _, Err(why), _) => Err(format!("{row} unset {why}")),
                    (_, _, _, Err(why)) => Err(format!("{row} mode {why}")),
                }
            }
            "bare-hud" => {
                // A slash-free LJOS_HUD_BIN is a PATH search. The mode 644
                // file in the working directory is not the program.
                let cwd = seat.dir.path().join("bare-cwd");
                let good = seat.dir.path().join("bare-good");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'DECOY %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o644);
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'PATHBIN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                both_flags(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", "ljos-hud"),
                        ("VISSUE_ROOT", ""),
                    ],
                    "PATHBIN",
                    Duration::from_secs(4),
                )
            }
            "bare-space" => {
                // The trailing space is the byte base keeps. The lookup
                // trims it, then searches PATH. The spaced file is not run.
                let cwd = seat.dir.path().join("space-cwd");
                let good = seat.dir.path().join("space-good");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'DECOY %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o644);
                script(
                    &cwd,
                    "ljos-hud ",
                    "#!/bin/sh\nprintf 'SPACED %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'PATHBIN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                both_flags(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", "ljos-hud "),
                        ("VISSUE_ROOT", ""),
                    ],
                    "PATHBIN",
                    Duration::from_secs(4),
                )
            }
            "empty-two" => {
                // An empty PATH component names a mode 644 file, then `bin`
                // names another, then an executable. Both flags run that
                // executable. execvp skips both mode 644 files.
                let cwd = seat.dir.path().join("two644");
                let good = seat.dir.path().join("two-good");
                std::fs::create_dir_all(cwd.join("bin")).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'DOT %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o644);
                script(
                    &cwd.join("bin"),
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'BIN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("bin/ljos-hud"), 0o644);
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'GOOD %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!(":bin:{}:/usr/bin:/bin", good.display());
                both_flags(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                )
            }
            "bare-absent" => {
                // A slash-free name with no regular file in the start
                // directory is missing. The PATH program does not run.
                let cwd = seat.dir.path().join("absent-cwd");
                let good = seat.dir.path().join("absent-good");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'PATHBIN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                one_budget_miss(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", "ljos-hud"),
                        ("VISSUE_ROOT", ""),
                    ],
                )
            }
            "bare-trail" => {
                // The trailing space stays in the variable. The trimmed
                // name is not a regular file, so neither that spaced file
                // nor the PATH program runs.
                let cwd = seat.dir.path().join("trail-cwd");
                let good = seat.dir.path().join("trail-good");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &cwd,
                    "ljos-hud ",
                    "#!/bin/sh\nprintf 'SPACED %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'PATHBIN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                one_budget_miss(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", "ljos-hud "),
                        ("VISSUE_ROOT", ""),
                    ],
                )
            }
            "bare-unset" => {
                // A mode 755 file of the slash-free name passes is_file.
                // An unset PATH is /bin then /usr/bin, so that file is not
                // executed. Both flags exit 1.
                let cwd = seat.dir.path().join("unset-name");
                std::fs::create_dir_all(&cwd).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'CWD %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o755);
                exec_enoent(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", ""),
                        ("LJOS_HUD_BIN", "ljos-hud"),
                        ("VISSUE_ROOT", ""),
                    ],
                )
            }
            "bare-park" => {
                // The start directory does not answer, so settle parks
                // before the slash-free check. The name is a regular file
                // there and PATH has a program. The check is the parked
                // directory: both flags miss, and nothing runs.
                let cwd = seat.dir.path().join("park-bare");
                let good = seat.dir.path().join("park-good");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'START %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o755);
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'PATHBIN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let path = format!("{}:/usr/bin:/bin", good.display());
                let cwd_s = cwd.to_str().unwrap();
                one_budget_miss(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", "ljos-hud"),
                        ("VISSUE_ROOT", ""),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", cwd_s),
                    ],
                )
            }
            "sib-real" | "abs-real" => {
                // realpath of this candidate does not answer. Base never
                // calls it: the sibling, or the absolute PATH entry, is
                // the program the stat already accepted. A later PATH
                // program must not run, and the command returns inside
                // the deadline.
                let raw = seat.dir.path().join(row);
                let later = seat.dir.path().join(format!("{row}-later"));
                let cwd = seat.dir.path().join(format!("{row}-cwd"));
                std::fs::create_dir_all(&raw).unwrap();
                std::fs::create_dir_all(&later).unwrap();
                std::fs::create_dir_all(&cwd).unwrap();
                let dir = canon(&raw);
                let label = if row == "sib-real" { "SIB" } else { "ABS" };
                script(
                    &dir,
                    "ljos-hud",
                    &format!(
                        "#!/bin/sh\nprintf '{label} %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n"
                    ),
                );
                script(
                    &later,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'LATER %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let program = if row == "sib-real" {
                    let program = dir.join("ljos");
                    ljos_cli::copy_executable(Path::new(env!("CARGO_BIN_EXE_ljos")), &program)
                        .unwrap();
                    program
                } else {
                    copied.clone()
                };
                let candidate = dir.join("ljos-hud");
                // The sibling row must not also find that file on PATH.
                // A miss has to be the later program, which is the wrong one.
                let path = if row == "sib-real" {
                    format!("{}:/usr/bin:/bin", later.display())
                } else {
                    format!("{}:{}:/usr/bin:/bin", dir.display(), later.display())
                };
                both_flags(
                    &seat,
                    &program,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_REAL", candidate.to_str().unwrap()),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    label,
                    Duration::from_secs(4),
                )
            }
            "sym-hud" | "sym-path" => {
                // Parked cwd. `../a/link` points outside TMPDIR, and
                // `../a/link/../ljos-hud` is the file beside that target.
                // Folding `..` selects `a/ljos-hud` instead. A tracker
                // root that is only whitespace keeps the bytes that were set.
                let nest = seat.dir.path().join("sym-nest");
                let outside = seat.dir.path().join("sym-else");
                let start = seat.dir.path().join("sym-start");
                std::fs::create_dir_all(nest.join("a")).unwrap();
                std::fs::create_dir_all(outside.join("sub")).unwrap();
                std::fs::create_dir_all(&start).unwrap();
                let link = nest.join("a/link");
                if !link.exists() {
                    link_dir(&outside.join("sub"), &link);
                }
                script(
                    &nest.join("a"),
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'LEX %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let root_key = if row == "sym-hud" {
                    "VISSUE_ROOT"
                } else {
                    "ISSUE_ROOT"
                };
                let root_bytes = if row == "sym-hud" { "  " } else { "\t" };
                script(
                    &outside,
                    "ljos-hud",
                    &format!(
                        "#!/bin/sh\nprintf 'KERN %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nprintf '%s' \"${root_key}\" > \"$LJOS_MARK/root\"\nexit 0\n"
                    ),
                );
                let nest_s = nest.to_str().unwrap();
                let start_s = start.to_str().unwrap();
                let hud = "../a/link/../ljos-hud";
                let path = "../a/link/..:/usr/bin:/bin";
                let (hud_bin, path_val) = if row == "sym-hud" {
                    (hud, "/usr/bin:/bin")
                } else {
                    ("", path)
                };
                let flags = both_flags(
                    &seat,
                    &copied,
                    &start,
                    &[
                        ("TMPDIR", nest_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", start_s),
                        ("PATH", path_val),
                        ("LJOS_HUD_BIN", hud_bin),
                        (root_key, root_bytes),
                    ],
                    "KERN",
                    Duration::from_secs(4),
                );
                match flags {
                    Err(why) => Err(format!("{row} {why}")),
                    Ok(()) => {
                        let got = std::fs::read(mark.join("root")).unwrap_or_default();
                        if got == root_bytes.as_bytes() {
                            Ok(())
                        } else {
                            Err(format!("{row} root bytes {got:?}"))
                        }
                    }
                }
            }
            "bare-park-unset" => {
                // Same park, with PATH unset. Base still misses in the
                // parked directory. It does not exec the slash-free name.
                let cwd = seat.dir.path().join("park-unset");
                std::fs::create_dir_all(&cwd).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'START %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o755);
                let cwd_s = cwd.to_str().unwrap();
                one_budget_miss(
                    &seat,
                    &copied,
                    &cwd,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("PATH", ""),
                        ("LJOS_HUD_BIN", "ljos-hud"),
                        ("VISSUE_ROOT", ""),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_EXACT", cwd_s),
                    ],
                )
            }
            "pad-env" => {
                // Leading and trailing space on the three roots. Base
                // leaves the bytes and runs the HUD. Trimming stores
                // `/tmp` or refuses the command.
                let cwd = seat.dir.path().join("pad-work");
                std::fs::create_dir_all(&cwd).unwrap();
                script(
                    seat.dir.path(),
                    "pad-hud",
                    "#!/bin/sh\nprintf '%s' \"$TMPDIR\" > \"$LJOS_MARK/tmp\"\nprintf '%s' \"$VISSUE_ROOT\" > \"$LJOS_MARK/vissue\"\nprintf '%s' \"$ISSUE_ROOT\" > \"$LJOS_MARK/issue\"\nexit 0\n",
                );
                let tmp_pad = " reltmp ";
                let root_pad = " rel ";
                let cwd_s = cwd.to_str().unwrap();
                let hud_path = seat.dir.path().join("pad-hud");
                let hud_s = hud_path.to_str().unwrap();
                let mut why = None;
                for flag in ["--foreground", "--hide"] {
                    for name in ["tmp", "vissue", "issue"] {
                        let _ = std::fs::remove_file(mark.join(name));
                    }
                    let (out, took) = seat.run(
                        &cwd,
                        &["hud", flag],
                        &[
                            ("TMPDIR", tmp_pad),
                            ("VISSUE_ROOT", root_pad),
                            ("ISSUE_ROOT", root_pad),
                            ("LJOS_HUD_BIN", hud_s),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", cwd_s),
                        ],
                    );
                    let tmp_got = std::fs::read(mark.join("tmp")).unwrap_or_default();
                    let v_got = std::fs::read(mark.join("vissue")).unwrap_or_default();
                    let i_got = std::fs::read(mark.join("issue")).unwrap_or_default();
                    if took >= Duration::from_secs(4)
                        || !out.status.success()
                        || tmp_got != tmp_pad.as_bytes()
                        || v_got != root_pad.as_bytes()
                        || i_got != root_pad.as_bytes()
                    {
                        why = Some(format!(
                            "{row} {flag} {took:?} code {:?} tmp {tmp_got:?} vissue {v_got:?} issue {i_got:?}: {}",
                            out.status.code(),
                            text(&out)
                        ));
                        break;
                    }
                }
                match why {
                    Some(text) => Err(text),
                    None => Ok(()),
                }
            }
            "hud-cwd" => {
                // The first PATH entry is the program. A later fifo is
                // not stated. The program's cwd is the parked directory,
                // so `wrote-here` lands there and not in the tracker.
                let cwd = seat.dir.path().join("hud-park");
                let good = seat.dir.path().join("path-good");
                let fifo = seat.dir.path().join("path-fifo");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\ntouch wrote-here\npwd -P > \"$LJOS_MARK/cwd\"\nprintf '%s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                #[expect(clippy::disallowed_methods, reason = "creates a fifo, not a git hook")]
                let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
                assert!(made.success(), "mkfifo {}", fifo.display());
                let program = good.join("ljos-hud");
                let watched = fifo.join("ljos-hud");
                let probed = mark.join("probed");
                let cwd_s = cwd.to_str().unwrap();
                let path = format!("{}:{}:/usr/bin:/bin", good.display(), fifo.display());
                let mut why = None;
                for flag in ["--foreground", "--hide"] {
                    let _ = std::fs::remove_file(&probed);
                    let _ = std::fs::remove_file(mark.join("which"));
                    let _ = std::fs::remove_file(mark.join("cwd"));
                    let _ = std::fs::remove_file(seat.tracker.join("wrote-here"));
                    let (out, took) = seat.run_at(
                        &copied,
                        &cwd,
                        &["hud", flag],
                        &[
                            ("TMPDIR", tmp_s),
                            ("LJOS_MARK", mark_s),
                            ("LD_PRELOAD", so_s),
                            ("SLOW_EXACT", cwd_s),
                            ("PATH", path.as_str()),
                            ("LJOS_HUD_BIN", " "),
                            ("LJOS_STAT_SYNC", program.to_str().unwrap()),
                            ("LJOS_STAT_WATCH", watched.to_str().unwrap()),
                            ("LJOS_STAT_MARK", probed.to_str().unwrap()),
                        ],
                    );
                    let body = read_trim(&mark.join("which"));
                    let recorded = read_trim(&mark.join("cwd"));
                    let parked = Path::new(&recorded);
                    let wrote_parked = parked
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("ljos-cwd-"))
                        && parked.join("wrote-here").is_file();
                    if took >= Duration::from_secs(4)
                        || !out.status.success()
                        || body != flag
                        || !wrote_parked
                        || seat.tracker.join("wrote-here").exists()
                        || probed.exists()
                    {
                        why = Some(format!(
                            "{row} {flag} {took:?} code {:?} marker {body:?} cwd {recorded:?} probed {}: {}",
                            out.status.code(),
                            probed.exists(),
                            text(&out)
                        ));
                        break;
                    }
                }
                match why {
                    Some(text) => Err(text),
                    None => Ok(()),
                }
            }
            "env-bytes" => {
                // Empty TMPDIR and unspaced relative roots keep their
                // bytes after the park. A create uses those bytes from
                // the parked directory.
                let cwd = seat.dir.path().join("env-work");
                let rel = cwd.join("reltmp");
                std::fs::create_dir_all(&rel).unwrap();
                script(
                    seat.dir.path(),
                    "env-hud",
                    "#!/bin/sh\nprintf '%s' \"$TMPDIR\" > \"$LJOS_MARK/tmp\"\nprintf '%s' \"$VISSUE_ROOT\" > \"$LJOS_MARK/vissue\"\nprintf '%s' \"$ISSUE_ROOT\" > \"$LJOS_MARK/issue\"\npwd -P > \"$LJOS_MARK/cwd\"\nif [ -n \"$TMPDIR\" ]; then\n  mkdir -p -- \"$TMPDIR\"\n  : > \"$TMPDIR/from-hud\"\nfi\nexit 0\n",
                );
                let hud = seat.dir.path().join("env-hud");
                let hud_s = hud.to_str().unwrap();
                let cwd_s = cwd.to_str().unwrap();
                let cases = [
                    ("\u{1}", "", "", "relv"),
                    ("relmiss", "relmiss", "reli", "relv"),
                    ("reltmp", "reltmp", "reli", "relv"),
                ];
                let mut why = None;
                for (tmp_set, tmp_bytes, issue, vissue) in cases {
                    for flag in ["--foreground", "--hide"] {
                        for name in ["tmp", "vissue", "issue", "cwd"] {
                            let _ = std::fs::remove_file(mark.join(name));
                        }
                        let _ = std::fs::remove_file(Path::new("/tmp/from-hud"));
                        let (out, took) = seat.run(
                            &cwd,
                            &["hud", flag],
                            &[
                                ("TMPDIR", tmp_set),
                                ("VISSUE_ROOT", vissue),
                                ("ISSUE_ROOT", issue),
                                ("LJOS_HUD_BIN", hud_s),
                                ("LJOS_MARK", mark_s),
                                ("LD_PRELOAD", so_s),
                                ("SLOW_EXACT", cwd_s),
                            ],
                        );
                        let got_tmp = std::fs::read(mark.join("tmp")).unwrap_or_default();
                        let got_v = std::fs::read(mark.join("vissue")).unwrap_or_default();
                        let got_i = std::fs::read(mark.join("issue")).unwrap_or_default();
                        let parked = read_trim(&mark.join("cwd"));
                        let park = Path::new(&parked);
                        let parked_name = park
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("");
                        let made = !tmp_bytes.is_empty()
                            && park.join(tmp_bytes).join("from-hud").is_file();
                        let leaked =
                            Path::new("/tmp/from-hud").exists() || rel.join("from-hud").is_file();
                        if took >= Duration::from_secs(4)
                            || !out.status.success()
                            || got_tmp != tmp_bytes.as_bytes()
                            || got_v != vissue.as_bytes()
                            || got_i != issue.as_bytes()
                            || !parked_name.starts_with("ljos-cwd-")
                            || (!tmp_bytes.is_empty() && !made)
                            || leaked
                        {
                            why = Some(format!(
                                "{row} {flag} tmp {tmp_set:?} {took:?} code {:?} bytes {got_tmp:?} v {got_v:?} i {got_i:?} cwd {parked:?} made {made} leaked {leaked}: {}",
                                out.status.code(),
                                text(&out)
                            ));
                            break;
                        }
                    }
                    if why.is_some() {
                        break;
                    }
                }
                match why {
                    Some(text) => Err(text),
                    None => Ok(()),
                }
            }
            "bare-argv" => {
                // An empty PATH entry holds a mode 644 ljos-hud. The later
                // ELF, relative or absolute, sees argv[0] ljos-hud.
                let cwd = seat.dir.path().join("argv-cwd");
                let relbin = cwd.join("bin");
                let absbin = seat.dir.path().join("argv-abs");
                std::fs::create_dir_all(&relbin).unwrap();
                std::fs::create_dir_all(&absbin).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'DECOY\\n' > \"$LJOS_MARK/argv0\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o644);
                let src = seat.dir.path().join("argv0.c");
                #[expect(
                    clippy::disallowed_methods,
                    reason = "writes a file that is not a git hook"
                )]
                std::fs::write(
                    &src,
                    r#"#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    const char *mark = getenv("LJOS_MARK");
    char path[4096];
    FILE *f;
    if (!mark || !argv[0]) return 2;
    if (snprintf(path, sizeof path, "%s/argv0", mark) >= (int)sizeof path) return 2;
    f = fopen(path, "w");
    if (!f) return 3;
    fputs(argv[0], f);
    if (argc > 1 && argv[1]) {
        fputc('\n', f);
        fputs(argv[1], f);
    }
    fclose(f);
    return 0;
}
"#,
                )
                .unwrap();
                let mut why = None;
                for (dir, label) in [(&relbin, "bin"), (&absbin, "abs")] {
                    let bin = dir.join("ljos-hud");
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "starts a program outside git hook code"
                    )]
                    let compiled = Command::new("gcc")
                        .args(["-O2", "-o"])
                        .arg(&bin)
                        .arg(&src)
                        .output()
                        .unwrap_or_else(|err| panic!("gcc: {err}"));
                    if !compiled.status.success() {
                        why = Some(format!(
                            "{row} gcc {label}: {}",
                            String::from_utf8_lossy(&compiled.stderr)
                        ));
                        break;
                    }
                }
                let rel_path = ":bin:/usr/bin:/bin";
                let abs_path = format!(":{}:/usr/bin:/bin", absbin.display());
                if why.is_none() {
                    for (path, label) in [(rel_path, "bin"), (abs_path.as_str(), "abs")] {
                        for flag in ["--foreground", "--hide"] {
                            let _ = std::fs::remove_file(mark.join("argv0"));
                            let (out, took) = seat.run_at(
                                &copied,
                                &cwd,
                                &["hud", flag],
                                &[
                                    ("TMPDIR", tmp_s),
                                    ("LJOS_MARK", mark_s),
                                    ("PATH", path),
                                    ("LJOS_HUD_BIN", ""),
                                    ("VISSUE_ROOT", ""),
                                ],
                            );
                            let body =
                                std::fs::read_to_string(mark.join("argv0")).unwrap_or_default();
                            let mut lines = body.lines();
                            let argv0 = lines.next().unwrap_or("");
                            let arg = lines.next().unwrap_or("");
                            if took >= Duration::from_secs(4)
                                || !out.status.success()
                                || argv0 != "ljos-hud"
                                || arg != flag
                            {
                                why = Some(format!(
                                    "{row} {label} {flag} {took:?} code {:?} argv0 {body:?}: {}",
                                    out.status.code(),
                                    text(&out)
                                ));
                                break;
                            }
                        }
                        if why.is_some() {
                            break;
                        }
                    }
                }
                match why {
                    Some(text) => Err(text),
                    None => Ok(()),
                }
            }
            "second-stat" => {
                // The first stat of this PATH ljos-hud succeeds. The
                // second stat sleeps. Both flags still run it: a deadline
                // on that second stat is not an answer.
                let good = seat.dir.path().join("second-good");
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &good,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'GOOD %s\\n' \"$1\" > \"$LJOS_MARK/which\"\nexit 0\n",
                );
                let hud = good.join("ljos-hud");
                let path = format!("{}:/usr/bin:/bin", good.display());
                both_flags(
                    &seat,
                    &copied,
                    &good,
                    &[
                        ("TMPDIR", tmp_s),
                        ("LJOS_MARK", mark_s),
                        ("LD_PRELOAD", so_s),
                        ("SLOW_NTH", "2"),
                        ("SLOW_NTH_PATH", hud.to_str().unwrap()),
                        ("PATH", path.as_str()),
                        ("LJOS_HUD_BIN", ""),
                        ("VISSUE_ROOT", ""),
                    ],
                    "GOOD",
                    Duration::from_secs(4),
                )
            }
            "bad-interp" => {
                // An empty PATH entry holds a mode 644 ljos-hud. The next
                // file is mode 755 and its interpreter is missing, or mode
                // 644. execvp of ljos-hud keeps searching and runs the ELF
                // with argv[0] ljos-hud. Both flags do.
                let cwd = seat.dir.path().join("interp-cwd");
                let bad_missing = seat.dir.path().join("interp-missing");
                let bad_mode = seat.dir.path().join("interp-mode");
                let good = seat.dir.path().join("interp-good");
                std::fs::create_dir_all(&cwd).unwrap();
                std::fs::create_dir_all(&bad_missing).unwrap();
                std::fs::create_dir_all(&bad_mode).unwrap();
                std::fs::create_dir_all(&good).unwrap();
                script(
                    &cwd,
                    "ljos-hud",
                    "#!/bin/sh\nprintf 'DECOY\\n' > \"$LJOS_MARK/argv0\"\nexit 0\n",
                );
                set_mode(&cwd.join("ljos-hud"), 0o644);
                script(
                    &bad_missing,
                    "ljos-hud",
                    "#!/no/such/hud-interp\nprintf 'BAD\\n' > \"$LJOS_MARK/argv0\"\nexit 0\n",
                );
                let interp = bad_mode.join("interp");
                write_file(&interp, "#!/bin/sh\nexit 0\n");
                set_mode(&interp, 0o644);
                script(
                    &bad_mode,
                    "ljos-hud",
                    &format!(
                        "#!{}\nprintf 'BAD\\n' > \"$LJOS_MARK/argv0\"\nexit 0\n",
                        interp.display()
                    ),
                );
                let src = seat.dir.path().join("interp-argv0.c");
                #[expect(
                    clippy::disallowed_methods,
                    reason = "writes a file that is not a git hook"
                )]
                std::fs::write(
                    &src,
                    r#"#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    const char *mark = getenv("LJOS_MARK");
    char path[4096];
    FILE *f;
    if (!mark || !argv[0]) return 2;
    if (snprintf(path, sizeof path, "%s/argv0", mark) >= (int)sizeof path) return 2;
    f = fopen(path, "w");
    if (!f) return 3;
    fputs(argv[0], f);
    if (argc > 1 && argv[1]) {
        fputc('\n', f);
        fputs(argv[1], f);
    }
    fclose(f);
    return 0;
}
"#,
                )
                .unwrap();
                let bin = good.join("ljos-hud");
                #[expect(
                    clippy::disallowed_methods,
                    reason = "starts a program outside git hook code"
                )]
                let compiled = Command::new("gcc")
                    .args(["-O2", "-o"])
                    .arg(&bin)
                    .arg(&src)
                    .output()
                    .unwrap_or_else(|err| panic!("gcc: {err}"));
                let mut why = if compiled.status.success() {
                    None
                } else {
                    Some(format!(
                        "{row} gcc: {}",
                        String::from_utf8_lossy(&compiled.stderr)
                    ))
                };
                for (dir, label) in [(&bad_missing, "enoent"), (&bad_mode, "eacces")] {
                    if why.is_some() {
                        break;
                    }
                    let path = format!(":{}:{}:/usr/bin:/bin", dir.display(), good.display());
                    for flag in ["--foreground", "--hide"] {
                        let _ = std::fs::remove_file(mark.join("argv0"));
                        let (out, took) = seat.run_at(
                            &copied,
                            &cwd,
                            &["hud", flag],
                            &[
                                ("TMPDIR", tmp_s),
                                ("LJOS_MARK", mark_s),
                                ("PATH", path.as_str()),
                                ("LJOS_HUD_BIN", ""),
                                ("VISSUE_ROOT", ""),
                            ],
                        );
                        let body = std::fs::read_to_string(mark.join("argv0")).unwrap_or_default();
                        let mut lines = body.lines();
                        let argv0 = lines.next().unwrap_or("");
                        let arg = lines.next().unwrap_or("");
                        if took >= Duration::from_secs(4)
                            || !out.status.success()
                            || argv0 != "ljos-hud"
                            || arg != flag
                        {
                            why = Some(format!(
                                "{row} {label} {flag} {took:?} code {:?} argv0 {body:?}: {}",
                                out.status.code(),
                                text(&out)
                            ));
                            break;
                        }
                    }
                    if why.is_some() {
                        break;
                    }
                }
                match why {
                    Some(text) => Err(text),
                    None => Ok(()),
                }
            }
            _ => unreachable!(),
        };
        if let Err(why) = err {
            missed.push(why);
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

fn exec_enoent(
    seat: &Seat,
    program: &Path,
    cwd: &Path,
    extra: &[(&str, &str)],
) -> Result<(), String> {
    for flag in ["--foreground", "--hide"] {
        let mark = extra
            .iter()
            .find(|(key, _)| *key == "LJOS_MARK")
            .map(|(_, value)| PathBuf::from(value))
            .unwrap();
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run_at(program, cwd, &["hud", flag], extra);
        let body = read_trim(&mark.join("which"));
        let reported = text(&out);
        if took >= Duration::from_secs(4)
            || out.status.code() != Some(1)
            || !body.is_empty()
            || !reported.contains("No such file or directory")
            || reported.contains("is not installed")
        {
            return Err(format!(
                "{flag} {took:?} code {:?} marker {body:?}: {reported}",
                out.status.code()
            ));
        }
    }
    Ok(())
}

fn exec_denied(
    seat: &Seat,
    program: &Path,
    cwd: &Path,
    extra: &[(&str, &str)],
) -> Result<(), String> {
    for flag in ["--foreground", "--hide"] {
        let mark = extra
            .iter()
            .find(|(key, _)| *key == "LJOS_MARK")
            .map(|(_, value)| PathBuf::from(value))
            .unwrap();
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run_at(program, cwd, &["hud", flag], extra);
        let body = read_trim(&mark.join("which"));
        if took >= Duration::from_secs(4)
            || out.status.code() != Some(1)
            || !body.is_empty()
            || !text(&out).contains("Permission denied")
        {
            return Err(format!(
                "{flag} {took:?} code {:?} marker {body:?}: {}",
                out.status.code(),
                text(&out)
            ));
        }
    }
    Ok(())
}

fn one_budget_miss(
    seat: &Seat,
    program: &Path,
    cwd: &Path,
    extra: &[(&str, &str)],
) -> Result<(), String> {
    for flag in ["--foreground", "--hide"] {
        let mark = extra
            .iter()
            .find(|(key, _)| *key == "LJOS_MARK")
            .map(|(_, value)| PathBuf::from(value))
            .unwrap();
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run_at(program, cwd, &["hud", flag], extra);
        let want = if flag == "--hide" { 0 } else { 127 };
        let body = read_trim(&mark.join("which"));
        if took >= Duration::from_millis(1600)
            || out.status.code() != Some(want)
            || !body.is_empty()
            || text(&out).contains("did not resolve")
        {
            return Err(format!(
                "{flag} {took:?} code {:?} marker {body:?}: {}",
                out.status.code(),
                text(&out)
            ));
        }
    }
    Ok(())
}

fn both_flags(
    seat: &Seat,
    program: &Path,
    cwd: &Path,
    extra: &[(&str, &str)],
    id: &str,
    limit: Duration,
) -> Result<(), String> {
    let mut seen = Vec::new();
    for flag in ["--foreground", "--hide"] {
        let mark = extra
            .iter()
            .find(|(key, _)| *key == "LJOS_MARK")
            .map(|(_, value)| PathBuf::from(value))
            .unwrap();
        let _ = std::fs::remove_file(mark.join("which"));
        let (out, took) = seat.run_at(program, cwd, &["hud", flag], extra);
        let body = read_trim(&mark.join("which"));
        if took >= limit || !out.status.success() || !body.starts_with(id) {
            return Err(format!("{flag} {took:?} marker {body:?}: {}", text(&out)));
        }
        seen.push(body);
    }
    if seen.len() == 2
        && seen[0].split_once(' ').map(|p| p.0) == seen[1].split_once(' ').map(|p| p.0)
    {
        Ok(())
    } else {
        Err(format!("flags diverged: {seen:?}"))
    }
}

fn parked_ok(passed: bool, marker: bool, why: &str) -> Result<(), String> {
    if passed && marker {
        Ok(())
    } else {
        Err(why.to_string())
    }
}

fn scratch(seat: &Seat) -> (PathBuf, PathBuf) {
    let mark = seat.dir.path().join("mark");
    let tmp = seat.dir.path().join("tmp");
    std::fs::create_dir_all(&mark).unwrap();
    std::fs::create_dir_all(&tmp).unwrap();
    (mark, tmp)
}
