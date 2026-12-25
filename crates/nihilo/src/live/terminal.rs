//! A pseudo terminal: whoever opens it sees the port of a USB adapter.

use nihilo_ir::Diag;
use rustix::fs::{Mode, OFlags, fcntl_getfl, fcntl_setfl, open};
use rustix::io::{Errno, read, write};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

pub struct End {
    ours: OwnedFd,
    /// What others open.
    theirs: PathBuf,
}

fn failed(what: &str, e: Errno) -> Diag {
    let help = "on Linux /dev/ptmx has to be there and /dev/pts mounted, also inside a container";
    Diag::error("T002", format!("cannot {what}: {}", std::io::Error::from(e))).help(help)
}

impl End {
    pub fn open(baud: Option<u32>) -> Result<End, Diag> {
        let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).map_err(|e| failed("open a pseudo terminal", e))?;
        grantpt(&ours).and_then(|()| unlockpt(&ours)).map_err(|e| failed("unlock a pseudo terminal", e))?;
        let name = ptsname(&ours, Vec::new()).map_err(|e| failed("name a pseudo terminal", e))?;
        let end = End { ours, theirs: PathBuf::from(name.to_string_lossy().into_owned()) };
        end.prepare(baud).map_err(|e| failed("set up a pseudo terminal", e))?;
        Ok(end)
    }

    /// Bytes as they are, without an echo. The setting outlives whoever opens and closes it.
    fn prepare(&self, baud: Option<u32>) -> Result<(), Errno> {
        let theirs = open(&self.theirs, OFlags::RDWR | OFlags::NOCTTY, Mode::empty())?;
        let mut how = tcgetattr(&theirs)?;
        how.make_raw();
        if let Some(baud) = baud {
            // The rate of the input follows, as long as nobody sets one.
            how.set_output_speed(baud)?;
        }
        tcsetattr(&theirs, OptionalActions::Now, &how)?;
        fcntl_setfl(&self.ours, fcntl_getfl(&self.ours)? | OFlags::NONBLOCK)
    }

    pub fn name(&self) -> String {
        self.theirs.display().to_string()
    }

    /// A link at a place that is the same the next time.
    pub fn leave(&self, at: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(&self.theirs, at)
    }

    /// Bits per second, as whoever came last has set them.
    pub fn baud(&self) -> Option<u32> {
        Some(tcgetattr(&self.ours).ok()?.output_speed())
    }

    /// 0 when nothing is there, or nobody.
    pub fn read(&mut self, to: &mut [u8]) -> Result<usize, Diag> {
        match read(&self.ours, to) {
            Ok(count) => Ok(count),
            Err(Errno::AGAIN | Errno::IO | Errno::INTR) => Ok(0),
            Err(e) => Err(failed(&format!("read from {}", self.name()), e)),
        }
    }

    /// Like an adapter it keeps what fits while a program does not read, and loses the rest.
    pub fn write(&mut self, mut bytes: &[u8]) -> Result<(), Diag> {
        while !bytes.is_empty() {
            match write(&self.ours, bytes) {
                Ok(count) => bytes = &bytes[count..],
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN | Errno::IO) => break,
                Err(e) => return Err(failed(&format!("write to {}", self.name()), e)),
            }
        }
        Ok(())
    }
}
