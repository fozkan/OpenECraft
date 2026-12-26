//! Programs that are given a time: stopped with the programs they started themselves when it is over.

use std::io::{self, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Runs `command` without input and collects its output; after `until` it is stopped with all it started, an error
/// `TimedOut`. Nothing else is stopped: what belongs to it is known to the system, not guessed from process ids.
pub fn output(command: &mut Command, until: Instant) -> io::Result<Output> {
    let mut child = tree::own(command).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let tree = tree::Tree::of(&child);
    let (stdout, stderr) = (read(child.stdout.take()), read(child.stderr.take()));
    // The pipes first: they end when no program of the tree holds them, and until `wait` took the exit code, the id of
    // the child belongs to no other process.
    let left = || until.saturating_duration_since(Instant::now());
    let texts = stdout.recv_timeout(left()).and_then(|out| Ok((out, stderr.recv_timeout(left())?)));
    let done = texts.ok().map(|(stdout, stderr)| {
        let mut status = child.try_wait();
        while matches!(status, Ok(None)) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
            status = child.try_wait();
        }
        status.map(|s| s.map(|status| Output { status, stdout, stderr }))
    });
    if let Some(output) = done.transpose()?.flatten() {
        return Ok(output);
    }
    tree.stop(&child);
    let _ = child.kill();
    let _ = child.wait();
    Err(io::ErrorKind::TimedOut.into())
}

/// What the pipe gives until its end. The thread is not waited for: it ends with the last program that holds the pipe.
fn read(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (send, text) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = send.send(buf);
    });
    text
}

/// A job object: the programs a program of the job starts belong to it too.
#[cfg(windows)]
mod tree {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};

    /// Null when the system gave none: then only the child itself is stopped.
    pub struct Tree(HANDLE);

    pub fn own(command: &mut Command) -> &mut Command {
        command
    }

    impl Tree {
        pub fn of(child: &Child) -> Tree {
            // SAFETY: both pointers may be null; the handle of the child lives as long as `child`.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if !job.is_null() {
                    AssignProcessToJobObject(job, child.as_raw_handle());
                }
                Tree(job)
            }
        }

        pub fn stop(&self, _: &Child) {
            if !self.0.is_null() {
                // SAFETY: a handle this object owns.
                unsafe { TerminateJobObject(self.0, 1) };
            }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: as above, closed once. What still runs in the job goes on.
                unsafe { CloseHandle(self.0) };
            }
        }
    }
}

/// A process group of its own.
#[cfg(unix)]
mod tree {
    use super::*;
    use std::os::unix::process::CommandExt;

    pub struct Tree;

    pub fn own(command: &mut Command) -> &mut Command {
        command.process_group(0)
    }

    impl Tree {
        pub fn of(_: &Child) -> Tree {
            Tree
        }

        /// The child leads the group and was not waited for, so that its id is still its own.
        pub fn stop(&self, child: &Child) {
            if let Some(group) = i32::try_from(child.id()).ok().filter(|id| *id > 1) {
                // SAFETY: sends a signal, touches no memory.
                unsafe { libc::kill(-group, libc::SIGKILL) };
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod tree {
    use super::*;

    pub struct Tree;

    pub fn own(command: &mut Command) -> &mut Command {
        command
    }

    impl Tree {
        pub fn of(_: &Child) -> Tree {
            Tree
        }

        pub fn stop(&self, _: &Child) {}
    }
}

#[cfg(test)]
mod tests;
