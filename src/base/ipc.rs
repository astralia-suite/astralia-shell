use std::ffi::CStr;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use calloop::generic::Generic;
use calloop::{Interest, LoopHandle, Mode, PostAction};

const ERROR_PREFIX: &str = "error: ";
const IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Answers one command: `Ok` is the reply, `Err` a message the client prints as an error.
pub type Handler<D> = fn(&mut D, &str) -> Result<String, String>;

/// The listening socket; dropping it unlinks the socket file.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
}

impl Server {
    pub fn bind(path: &Path) -> io::Result<Server> {
        // Only reached with the instance lock held, so this file is stale.
        let _ = fs::remove_file(path);
        let listener =
            UnixListener::bind(path).map_err(|e| io::Error::new(e.kind(), format!("bind {}: {e}", path.display())))?;
        listener.set_nonblocking(true)?;
        Ok(Server { listener, path: path.to_owned() })
    }

    fn accept_all<D>(&self, data: &mut D, handler: Handler<D>) {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => serve(stream, data, handler),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) => {
                    ::log::error!("ipc: accept: {e}");
                    return;
                }
            }
        }
    }
}

impl AsFd for Server {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn set_timeouts(stream: &UnixStream) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))
}

// Blocking read per client; move to a per-client nonblocking source if a slow client ever stalls frames
fn serve<D>(mut stream: UnixStream, data: &mut D, handler: Handler<D>) {
    if let Err(e) = stream.set_nonblocking(false).and_then(|_| set_timeouts(&stream)) {
        ::log::error!("ipc: client setup: {e}");
        return;
    }
    let mut buf = [0u8; 256];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let command = String::from_utf8_lossy(&buf[..n]);
    let command = command.trim_end_matches(['\r', '\n']);
    ::log::info!("ipc: {command}");
    let reply = match handler(data, command) {
        Ok(reply) => reply,
        Err(message) => format!("{ERROR_PREFIX}{message}"),
    };
    let _ = stream.write_all(reply.as_bytes());
}

pub fn insert<D: 'static>(handle: &LoopHandle<'static, D>, server: Server, handler: Handler<D>) -> io::Result<()> {
    handle
        .insert_source(Generic::new(server, Interest::READ, Mode::Level), move |_, server, data: &mut D| {
            server.accept_all(data, handler);
            Ok(PostAction::Continue)
        })
        .map_err(|e| io::Error::other(e.error))?;
    Ok(())
}

/// `strerror` text without Rust's ` (os error N)` suffix.
fn os_message(e: &io::Error) -> String {
    match e.raw_os_error() {
        // SAFETY: strerror returns a valid C string; the client is single-threaded.
        Some(code) => unsafe { CStr::from_ptr(libc::strerror(code)) }.to_string_lossy().into_owned(),
        None => e.to_string(),
    }
}

pub fn run_client(path: &Path, command: &str) -> ExitCode {
    let mut stream = match UnixStream::connect(path) {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!("astralia: no running instance ({}: {})", path.display(), os_message(&e));
            return ExitCode::FAILURE;
        }
    };
    let _ = set_timeouts(&stream);
    let _ = stream.write_all(format!("{command}\n").as_bytes());
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let response = String::from_utf8_lossy(&response);
    if let Some(error) = response.strip_prefix(ERROR_PREFIX) {
        eprint!("astralia: {error}");
        return ExitCode::FAILURE;
    }
    let _ = io::stdout().write_all(response.as_bytes());
    ExitCode::SUCCESS
}
