//! The line between this program and a simulation: a socket where there is one, elsewhere the pipes of
//! standard input and output. Reading and writing never take much longer than [`PAUSE`]; an error of the kind
//! `WouldBlock` or `TimedOut` then says that nothing has come or gone.

use super::link::PAUSE;
use std::io::{Error, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};

#[cfg(unix)]
pub use socket::{Line, signal};

#[cfg(windows)]
pub use pipes::{Line, signal};

#[cfg(unix)]
mod socket {
    use super::*;
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::ExitStatusExt;

    pub struct Line {
        wire: UnixStream,
        stderr: UnixStream,
    }

    impl Line {
        pub fn to(mut command: Command) -> Result<(Child, Line), Error> {
            let (wire, its_wire) = UnixStream::pair()?;
            let (stderr, its_stderr) = UnixStream::pair()?;
            wire.set_read_timeout(Some(PAUSE))?;
            wire.set_write_timeout(Some(PAUSE))?;
            stderr.set_nonblocking(true)?;
            command.stdin(OwnedFd::from(its_wire)).stdout(Stdio::null()).stderr(OwnedFd::from(its_stderr));
            Ok((command.spawn()?, Line { wire, stderr }))
        }

        pub fn read(&mut self, to: &mut [u8]) -> Result<usize, Error> {
            self.wire.read(to)
        }

        pub fn write(&mut self, from: &[u8]) -> Result<usize, Error> {
            self.wire.write(from)
        }

        /// What there is of standard error.
        pub fn complaints(&mut self, to: &mut [u8]) -> Result<usize, Error> {
            self.stderr.read(to)
        }
    }

    /// The signal a process died of.
    pub fn signal(status: ExitStatus) -> Option<i32> {
        status.signal()
    }
}

/// A pipe of Windows keeps whoever reads or writes for as long as it takes, so threads do it. They
/// end with the process at the other end.
#[cfg(windows)]
mod pipes {
    use super::super::link::{CHUNK, WORDS};
    use super::*;
    use std::io::ErrorKind;
    use std::os::windows::process::CommandExt;
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, channel, sync_channel};
    use std::thread::Builder;

    /// CREATE_NO_WINDOW: a program with a window of its own shall not open a console for each simulation.
    const NO_WINDOW: u32 = 0x0800_0000;
    /// Pieces that wait here before the simulation has to.
    const AHEAD: usize = 4;

    pub struct Line {
        questions: Sender<Vec<u8>>,
        /// An answer for each piece of a question that has gone.
        gone: Receiver<Result<(), Error>>,
        /// Whether one is on its way.
        busy: bool,
        answers: Receiver<Vec<u8>>,
        /// The rest of the piece that is being read.
        piece: std::io::Cursor<Vec<u8>>,
        stderr: Receiver<Vec<u8>>,
    }

    fn drain(mut from: impl Read, size: usize, to: SyncSender<Vec<u8>>) {
        let mut some = vec![0; size];
        while let Ok(count @ 1..) = from.read(&mut some) {
            if to.send(some[..count].to_vec()).is_err() {
                return;
            }
        }
    }

    impl Line {
        pub fn to(mut command: Command) -> Result<(Child, Line), Error> {
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW);
            let mut child = command.spawn()?;
            let missing = || Error::from(ErrorKind::BrokenPipe);
            let mut stdin = child.stdin.take().ok_or_else(missing)?;
            let stdout = child.stdout.take().ok_or_else(missing)?;
            let complaints = child.stderr.take().ok_or_else(missing)?;
            let (questions, asked) = channel::<Vec<u8>>();
            let (told, gone) = channel();
            let (heard, answers) = sync_channel(AHEAD);
            // Without a limit it would have to be read all the time.
            let (cried, stderr) = sync_channel(1 << 16);
            Builder::new().name("questions".into()).spawn(move || {
                for piece in asked {
                    if told.send(stdin.write_all(&piece)).is_err() {
                        return;
                    }
                }
            })?;
            Builder::new().name("answers".into()).spawn(move || drain(stdout, CHUNK, heard))?;
            Builder::new().name("complaints".into()).spawn(move || drain(complaints, WORDS, cried))?;
            Ok((child, Line { questions, gone, busy: false, answers, piece: Default::default(), stderr }))
        }

        pub fn read(&mut self, to: &mut [u8]) -> Result<usize, Error> {
            loop {
                match self.piece.read(to)? {
                    0 if !to.is_empty() => {}
                    count => return Ok(count),
                }
                match self.answers.recv_timeout(PAUSE) {
                    Ok(piece) => self.piece = std::io::Cursor::new(piece),
                    Err(RecvTimeoutError::Timeout) => return Err(ErrorKind::TimedOut.into()),
                    Err(RecvTimeoutError::Disconnected) => return Ok(0),
                }
            }
        }

        pub fn write(&mut self, from: &[u8]) -> Result<usize, Error> {
            if self.busy {
                match self.gone.recv_timeout(PAUSE) {
                    Ok(how) => how?,
                    Err(RecvTimeoutError::Timeout) => return Err(ErrorKind::TimedOut.into()),
                    Err(RecvTimeoutError::Disconnected) => return Err(ErrorKind::BrokenPipe.into()),
                }
                self.busy = false;
            }
            let piece = &from[..from.len().min(CHUNK)];
            self.questions.send(piece.to_vec()).map_err(|_| Error::from(ErrorKind::BrokenPipe))?;
            self.busy = true;
            Ok(piece.len())
        }

        /// What there is of standard error; at most [`WORDS`] bytes at a time.
        pub fn complaints(&mut self, to: &mut [u8]) -> Result<usize, Error> {
            match self.stderr.try_recv() {
                Ok(piece) => {
                    to[..piece.len()].copy_from_slice(&piece);
                    Ok(piece.len())
                }
                Err(TryRecvError::Empty) => Err(ErrorKind::WouldBlock.into()),
                Err(TryRecvError::Disconnected) => Ok(0),
            }
        }
    }

    /// Windows has none.
    pub fn signal(_: ExitStatus) -> Option<i32> {
        None
    }
}
