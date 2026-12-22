use std::io::BufReader;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::client_session::ClientSession;
use crate::client_suite_error::ClientSuiteError;
use crate::http_message::{self, HttpRequest};

/// How long a connection may send nothing before the server takes the next one.
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// A [`ClientSession`] served on a local port, one connection at a time.
#[derive(Debug)]
pub struct FakeServer {
    address: SocketAddr,
    is_stopping: Arc<AtomicBool>,
    serving: JoinHandle<ClientSession>,
}

impl FakeServer {
    /// Serves `session` on a free port of 127.0.0.1 until [`FakeServer::stop`].
    ///
    /// # Errors
    ///
    /// No local port can be listened on.
    pub fn start(session: ClientSession) -> Result<Self, ClientSuiteError> {
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(ClientSuiteError::Listen)?;
        let address = listener.local_addr().map_err(ClientSuiteError::Listen)?;
        let is_stopping = Arc::new(AtomicBool::new(false));
        let stop_asked = Arc::clone(&is_stopping);
        let serving = thread::spawn(move || serve(&listener, session, &stop_asked));

        Ok(Self {
            address,
            is_stopping,
            serving,
        })
    }

    /// The base URL the generated client calls.
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Takes no further connection and gives the session back.
    ///
    /// # Errors
    ///
    /// The server cannot be woken, or its thread failed.
    pub fn stop(self) -> Result<ClientSession, ClientSuiteError> {
        self.is_stopping.store(true, Ordering::SeqCst);

        // The thread waits in `accept`; this connection lets it see the flag.
        TcpStream::connect(self.address).map_err(ClientSuiteError::Listen)?;

        self.serving
            .join()
            .map_err(|_| ClientSuiteError::ServerStopped)
    }
}

fn serve(
    listener: &TcpListener,
    mut session: ClientSession,
    is_stopping: &AtomicBool,
) -> ClientSession {
    for connection in listener.incoming() {
        if is_stopping.load(Ordering::SeqCst) {
            break;
        }

        match connection {
            Ok(stream) => serve_connection(stream, &mut session),
            Err(error) => {
                session.refuse(500, format!("a connection was lost: {error}"));
            }
        }
    }

    session
}

fn serve_connection(stream: TcpStream, session: &mut ClientSession) {
    if let Err(error) = stream.set_read_timeout(Some(READ_TIMEOUT)) {
        session.refuse(500, format!("a connection has no read timeout: {error}"));

        return;
    }

    let mut reader = BufReader::new(stream);
    let response = match HttpRequest::read_from(&mut reader) {
        Ok(Some(request)) => session.answer(&request),
        // A connection a client opened and never used.
        Ok(None) => return,
        Err(fault) => session.refuse(400, format!("a request the server cannot read: {fault}")),
    };

    if let Err(error) = http_message::write_response(reader.get_mut(), &response) {
        session.refuse(500, format!("a response was not received: {error}"));
    }
}
