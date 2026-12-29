//! The server of the viewer settings alone ([`ViewerServer`]): the Preferences page, its
//! stream of messages and the request that changes the viewer settings.

use std::fmt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use serde_json::{Value, json};
use tiny_http::{Method, Request};

use super::http::reply;
use super::viewer::{self, Viewer};
use super::{ASSETS, EVENTS, PREFERENCES, Port, ServeError, VIEWER, accept, from_own_page, listen, server_name, stream, tools};
use crate::watch::editor::Editors;
use crate::watch::viewer::{SharedViewer, Subscription, ViewerFile};

/// The server of the viewer settings alone: the Preferences page, which shows the viewer
/// settings apart from any document, its stream of messages and the request that changes the
/// settings.
///
/// A program that shows the viewer settings in a window of their own, belonging to no
/// document, starts this server once and keeps it while it needs that window: FLM's desktop
/// application starts it at the first request for its Preferences window, through the
/// preview module of the crate `flm`, and keeps it until it quits. Start it with
/// [`ViewerServer::start`], and open [`ViewerServer::url`] in a browser or a web view. The
/// server builds nothing and watches no file. It listens on this machine's loopback address
/// only (`127.0.0.1`), at a port its caller chooses ([`Port`]), and stops when it is
/// dropped.
///
/// **What it serves.** The tools page at [`PREFERENCES`], which at this address shows the
/// viewer settings alone, and the files it uses, under [`ASSETS`], as the server of a
/// document serves them (see the [module documentation](super), "What it serves"); the
/// stream of messages at [`EVENTS`]; and the request that changes the viewer settings, a
/// `POST` of [`VIEWER`]. Every other address is answered with `404`. Every answer tells the
/// browser not to keep it and closes its connection; a `POST` is carried out only when it
/// comes from a page that this server served, or from no page at all, as for the server of
/// a document (see the [module documentation](super), "Only the preview's own page can
/// act").
///
/// **The stream of messages** sends `hello` first on every connection, with four fields:
/// `server`, an identifier the server makes when it starts, as the server of a document
/// does; `build`, always `null`; and `editors` and `viewer`, the editors and the viewer
/// settings, as the `hello` of a document's server gives them. Then it sends the message
/// `viewer` after each change of the viewer settings, with the fields `editors` and
/// `viewer` again.
///
/// **The viewer settings** are those of the process ([`SharedViewer`]), the value that the
/// program gives to each server it starts, which this server subscribes to until it stops.
/// A change made through this server writes the file once and reaches the pages of every
/// server that shares the value, and a change made through the server of a document reaches
/// the pages of this one. A `POST` of [`VIEWER`] is answered as by the server of a document
/// (see the [module documentation](super), "The viewer settings"); the editor of the
/// program's command line, when [`Editors::preferred`] gives one, counts until a page of
/// this server chooses an editor.
pub struct ViewerServer {
    http: Arc<tiny_http::Server>,
    address: SocketAddr,
    shared: Arc<Shared>,
    stopping: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
    /// The subscription to the viewer settings, through which this server tells its pages
    /// each change; dropped first when the server stops.
    subscription: Option<Subscription>,
}

impl fmt::Debug for ViewerServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ViewerServer").field("address", &self.address).finish_non_exhaustive()
    }
}

/// What the threads of the server share.
struct Shared {
    /// The identifier of this server, sent to every page.
    server: String,
    /// The origin of the pages this server serves, `http://127.0.0.1:PORT`: the only origin
    /// whose `POST` requests are carried out.
    origin: String,
    /// The editors found, and the editor and the editor command the command line gives.
    editors: Editors,
    /// The viewer settings of the process.
    viewer: SharedViewer,
    /// Whether the editor the program's command line asks for still counts over the viewer
    /// settings' ([`Viewer::preferred`]); changed only while the viewer settings are locked.
    preferred: AtomicBool,
    /// The open streams: each takes the messages, framed, for its own thread to write.
    clients: Mutex<Vec<Sender<String>>>,
}

impl Shared {
    /// The open streams. The viewer settings are locked ([`SharedViewer::lock`]) before the
    /// streams when both are held: a change sends the message `viewer` while it holds the
    /// viewer settings.
    fn clients(&self) -> MutexGuard<'_, Vec<Sender<String>>> {
        self.clients.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The viewer settings `file`, as this server reads them.
    fn seen<'v>(&self, file: &'v ViewerFile) -> Viewer<'v> {
        Viewer::seen(file, &self.preferred)
    }
}

impl ViewerServer {
    /// Starts the server, listening at `port`, for the viewer settings `viewer`, those of the
    /// process, which the server subscribes to until it stops, to tell its pages each change.
    /// `editors` are the editors found on this machine ([`Editors::find`]) and the editor
    /// command, which the server lists to its pages, and among which a page chooses the
    /// editor.
    ///
    /// # Errors
    ///
    /// Returns a [`ServeError`] when no port can be listened at.
    pub fn start(port: Port, editors: Editors, viewer: &SharedViewer) -> Result<ViewerServer, ServeError> {
        let (http, address) = listen(port)?;
        let http = Arc::new(http);
        let shared = Arc::new(Shared {
            server: server_name(address),
            origin: format!("http://{address}"),
            editors,
            viewer: viewer.clone(),
            preferred: AtomicBool::new(true),
            clients: Mutex::new(Vec::new()),
        });
        let subscription = {
            let shared = Arc::downgrade(&shared);
            viewer.subscribe(move |file| {
                if let Some(shared) = shared.upgrade() {
                    let message = viewer::tell(&shared.seen(file), &shared.editors);
                    shared.clients().retain(|client| client.send(message.clone()).is_ok());
                }
            })
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let accepting = accept(&http, &stopping, &shared, answer);
        Ok(ViewerServer { http, address, shared, stopping, accepting: Some(accepting), subscription: Some(subscription) })
    }

    /// Returns the address and the port the server listens at, on this machine's loopback
    /// address.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Returns the address of the Preferences page,
    /// `http://127.0.0.1:PORT/.flm-preview/preferences`, which a browser or a web view opens.
    pub fn url(&self) -> String {
        format!("http://{}{PREFERENCES}", self.address)
    }
}

impl Drop for ViewerServer {
    fn drop(&mut self) {
        self.subscription = None;
        self.stopping.store(true, Ordering::SeqCst);
        self.http.unblock();
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
        // Each stream's thread ends once its sender is gone, closing its connection.
        self.shared.clients().clear();
    }
}

/// Answers `request`: see [`ViewerServer`], "What it serves".
fn answer(shared: &Arc<Shared>, request: Request) {
    // The path alone: a query or a fragment names nothing the server serves.
    let path = request.url().split(['?', '#']).next().unwrap_or_default().to_owned();
    let method = request.method().clone();
    if method == Method::Post && !from_own_page(&shared.origin, &request) {
        let reason = format!("This request must come from the Preferences page at ‘{}{PREFERENCES}’", shared.origin);
        reply(request, 403, Some("text/plain"), None, reason.as_bytes());
        return;
    }
    match (path.as_str(), method) {
        (EVENTS, Method::Get) => stream_viewer(shared, request),
        (VIEWER, Method::Post) => viewer::change(&shared.viewer, &shared.editors, &shared.preferred, request),
        (EVENTS | VIEWER, _) => reply(request, 405, None, None, b""),
        (PREFERENCES, _) => tools::serve_index(request),
        (path, _) => match path.strip_prefix(ASSETS) {
            Some(asset) => tools::serve_asset(request, asset),
            None => reply(request, 404, None, None, b""),
        },
    }
}

/// Opens a stream of messages over `request`'s connection: `hello`, then every message
/// `viewer`; once the server stops, the end of the stream.
fn stream_viewer(shared: &Shared, request: Request) {
    let (send, messages) = channel::<String>();
    {
        // The viewer settings are held until the stream is among the clients, so that a
        // change made meanwhile reaches it.
        let lock = shared.viewer.lock();
        let mut hello = json!({ "server": shared.server, "build": null });
        if let Value::Object(fields) = &mut hello {
            fields.extend(shared.seen(lock.file()).fields(&shared.editors));
        }
        let _ = send.send(stream::hello(&hello));
        shared.clients().push(send);
    }
    stream::write(request, messages);
}
