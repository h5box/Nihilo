//! A port of TCP that only this computer can reach, for one program at a time. It carries the bytes of the
//! cable and nothing else, as `socket://` of pyserial expects it. Nobody can set a rate.

use nihilo_ir::Diag;
use std::io::{Error, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;

pub struct End {
    listener: TcpListener,
    at: SocketAddr,
    theirs: Option<TcpStream>,
}

fn failed(what: &str, e: Error) -> Diag {
    let help = "a firewall or a guard against viruses may forbid programs to listen on 127.0.0.1";
    Diag::error("T002", format!("cannot {what}: {e}")).help(help)
}

impl End {
    pub fn open() -> Result<End, Diag> {
        let failed = |e| failed("open a port", e);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        Ok(End { at: listener.local_addr().map_err(failed)?, listener, theirs: None })
    }

    pub fn name(&self) -> String {
        format!("socket://{}", self.at)
    }

    /// A file with the address, at a place that is the same the next time.
    pub fn leave(&self, at: &Path) -> std::io::Result<()> {
        std::fs::write(at, self.name())
    }

    /// Whether a program is at the other end, as far as [`End::read`] has seen.
    pub fn is_connected(&self) -> bool {
        self.theirs.is_some()
    }

    /// Whoever is connected, or is just waiting for it.
    fn partner(&mut self) -> Result<Option<&mut TcpStream>, Diag> {
        if self.theirs.is_none() {
            self.theirs = match self.listener.accept() {
                Ok((stream, _)) => {
                    let ready = stream.set_nonblocking(true).and_then(|()| stream.set_nodelay(true));
                    ready.ok().map(|()| stream)
                }
                // Also those who have left before their turn came.
                Err(e) if passing(&e) || gone(&e) => None,
                Err(e) => return Err(failed(&format!("listen at {}", self.name()), e)),
            };
        }
        Ok(self.theirs.as_mut())
    }

    /// Whoever else comes is told so by the end of the connection, and does not wait for a turn that nobody has promised.
    pub fn turns_away(&mut self) {
        while self.is_connected() && self.listener.accept().is_ok() {}
    }

    /// 0 when nothing is there, or nobody.
    pub fn read(&mut self, to: &mut [u8]) -> Result<usize, Diag> {
        let Some(stream) = self.partner()? else { return Ok(0) };
        match stream.read(to) {
            Ok(count @ 1..) => Ok(count),
            Err(e) if passing(&e) => Ok(0),
            // The next one may come.
            _ => {
                self.theirs = None;
                Ok(0)
            }
        }
    }

    /// Like an adapter it keeps what fits while a program does not read, and loses the rest.
    pub fn write(&mut self, mut bytes: &[u8]) -> Result<(), Diag> {
        let Some(stream) = self.partner()? else { return Ok(()) };
        while !bytes.is_empty() {
            match stream.write(bytes) {
                Ok(count @ 1..) => bytes = &bytes[count..],
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if passing(&e) => break,
                _ => {
                    self.theirs = None;
                    break;
                }
            }
        }
        Ok(())
    }
}

fn passing(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted)
}

fn gone(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe)
}
