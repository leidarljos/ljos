//! Wait for the children a long-lived caller leaves running after it replies.
//! Keep their handles separate from children whose exit status a caller needs.

use std::io;
use std::ops::{Deref, DerefMut};
use std::process::{Child, Command};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

static QUEUE: Mutex<Option<mpsc::Sender<Child>>> = Mutex::new(None);

pub(super) struct Waiter(mpsc::Sender<Child>);

impl Waiter {
    /// Reserve the waiter before starting a child. If the thread cannot start,
    /// the caller still owns no process.
    pub(super) fn ready() -> io::Result<Self> {
        let mut queue = QUEUE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(tx) = queue.as_ref() {
            return Ok(Self(tx.clone()));
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("child-wait".into())
            .spawn(move || reap(rx))?;
        *queue = Some(tx.clone());
        Ok(Self(tx))
    }

    pub(super) fn watch(&self, mut child: Child) {
        drop(child.stdin.take());
        if let Err(mut err) = self.0.send(child) {
            // Keep ownership if the worker exits unexpectedly.
            let _ = err.0.wait();
        }
    }
}

pub(super) fn spawn(command: &mut Command) -> io::Result<()> {
    let waiter = Waiter::ready()?;
    waiter.watch(command.spawn()?);
    Ok(())
}

/// A failed exchange can return through any read or write. Keep the child
/// until the normal wait completes or the failed exchange hands it off.
pub(super) struct Forwarded {
    waiter: Waiter,
    child: Option<Child>,
}

impl Forwarded {
    pub(super) fn start(spawn: impl FnOnce() -> io::Result<Child>) -> io::Result<Self> {
        let waiter = Waiter::ready()?;
        Ok(Self {
            waiter,
            child: Some(spawn()?),
        })
    }

    pub(super) fn child_mut(&mut self) -> &mut Child {
        self.child.as_mut().expect("only Drop takes the child")
    }
}

impl Drop for Forwarded {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => {
                    drop(child.stdin.take());
                    let _ = child.kill();
                }
                Err(_) => {}
            }
            self.waiter.watch(child);
        }
    }
}

/// A child whose exit this process collects, whatever its caller's wait
/// does. A caller that stops waiting, at a deadline or on an early return,
/// drops it, and the waiter takes a child that still has an exit to give.
/// A process that lives for hours keeps no zombie that way. A zombie's pid
/// still answers a signal, so a lock file that names it reads as held.
pub(super) struct Watched(Option<Child>);

impl Watched {
    pub(super) fn new(child: Child) -> Self {
        Self(Some(child))
    }
}

impl Deref for Watched {
    type Target = Child;

    fn deref(&self) -> &Child {
        self.0.as_ref().expect("only Drop takes the child")
    }
}

impl DerefMut for Watched {
    fn deref_mut(&mut self) -> &mut Child {
        self.0.as_mut().expect("only Drop takes the child")
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let Some(mut child) = self.0.take() else {
            return;
        };
        // A collected child has given its exit. One that cannot be waited
        // for is no child of this process, and the waiter could not
        // collect it either.
        if matches!(child.try_wait(), Ok(None)) {
            if let Ok(waiter) = Waiter::ready() {
                waiter.watch(child);
            }
        }
    }
}

fn reap(rx: mpsc::Receiver<Child>) {
    let mut children = Vec::new();
    loop {
        // Sleep indefinitely while idle. A long-lived helper must never
        // prevent collection of a short-lived one that starts behind it.
        if children.is_empty() {
            let Ok(child) = rx.recv() else {
                return;
            };
            children.push(child);
        } else {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(child) => children.push(child),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    for mut child in children {
                        let _ = child.wait();
                    }
                    return;
                }
            }
        }
        children.retain_mut(|child| match child.try_wait() {
            Ok(status) => status.is_none(),
            Err(err) => err.kind() == io::ErrorKind::Interrupted,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    use std::time::Instant;

    fn wait_for_collection(ids: &[u32]) {
        // A zombie still answers signal 0 until its parent collects it.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let left = ids.iter().filter(|&&pid| crate::pid_alive(pid)).count();
            if left == 0 {
                return;
            }
            assert!(Instant::now() < deadline, "{left} unreaped children");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn reaps_short_children_while_a_helper_lives_and_preserves_other_statuses() {
        let _env_read = crate::test_env_read_lock();
        let mut long = crate::program("cat")
            .unwrap()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pipe = long.stdin.take().unwrap();
        let pid = long.id();
        Waiter::ready().unwrap().watch(long);

        let mut other = crate::program("false").unwrap().spawn().unwrap();
        let mut ids = Vec::new();
        for _ in 0..12 {
            let child = crate::program("true").unwrap().spawn().unwrap();
            ids.push(child.id());
            Waiter::ready().unwrap().watch(child);
        }
        wait_for_collection(&ids);
        assert!(crate::pid_alive(pid));
        assert_eq!(other.wait().unwrap().code(), Some(1));
        drop(pipe);
        wait_for_collection(&[pid]);
    }

    #[test]
    fn a_child_let_go_while_it_runs_is_collected_when_it_ends() {
        let _env_read = crate::test_env_read_lock();
        let mut child = Watched::new(
            crate::program("cat")
                .unwrap()
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let pid = child.id();
        let pipe = child.stdin.take().unwrap();
        drop(child);
        assert!(crate::pid_alive(pid));
        // The end of its input ends `cat`. Only the waiter collects it now.
        drop(pipe);
        wait_for_collection(&[pid]);
    }

    #[test]
    fn a_child_collected_by_its_caller_is_left_alone() {
        let _env_read = crate::test_env_read_lock();
        let mut child = Watched::new(crate::program("true").unwrap().spawn().unwrap());
        assert!(child.wait().unwrap().success());
        drop(child);
    }

    #[test]
    fn failed_spawn_returns_the_error() {
        let _env_read = crate::test_env_read_lock();
        let mut cmd = crate::program("/dev/null/missing").unwrap();
        assert!(spawn(&mut cmd).is_err());
    }
}
