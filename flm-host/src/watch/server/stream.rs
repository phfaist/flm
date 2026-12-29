//! The stream of messages: server-sent events, `hello` first on every connection, then each
//! message the server sends to every open stream. The server of the viewer settings alone
//! ([`super::ViewerServer`]) writes its streams with [`hello`] and [`write`] too.

use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use serde_json::{Value, json};
use tiny_http::Request;

use super::Shared;

/// One server-sent event: its name, and its data on one line.
pub(super) fn frame(event: &str, data: &Value) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

/// The first message of every stream: `hello`, with the fields `fields`, after the time the
/// browser waits before it connects again, a second rather than its default three.
pub(super) fn hello(fields: &Value) -> String {
    format!("retry: 1000\n{}", frame("hello", fields))
}

/// Opens a stream of messages over `request`'s connection: the head of the answer, then
/// `hello`, then, while a build runs, the last `progress` message sent for it, then every
/// message sent to the clients ([`write`]); once the server stops, the end of the stream.
pub(super) fn stream(shared: &Arc<Shared>, request: Request) {
    let (send, messages) = channel::<String>();
    {
        // The viewer settings are held until the stream is among the clients, so that a
        // change made meanwhile reaches it ([`Shared::seen`] gives the order of the locks).
        let lock = shared.viewer.lock();
        let viewer = shared.seen(lock.file());
        let mut state = shared.state();
        let output_build = state.output.as_ref().map(|(build, _)| *build);
        let mut hello = json!({
            "server": shared.server,
            "document": shared.document,
            "build": output_build,
            "building": state.building,
            "help": shared.services.help().is_some(),
            "export_as": shared.services.place_chooser().is_some(),
        });
        if let Value::Object(fields) = &mut hello {
            fields.extend(viewer.fields(&shared.editors));
            fields.extend(state.snapshot.fields());
            fields.extend(state.served());
        }
        let _ = send.send(self::hello(&hello));
        // A stream opened while a build runs gets the last progress text sent for it: the
        // server sends the text again only once it changes.
        if let (true, Some(text)) = (state.building, &state.told.text) {
            let _ = send.send(frame("progress", &json!({ "text": text })));
        }
        state.clients.push(send);
    }
    write(request, messages);
}

/// Writes a stream of messages over `request`'s connection, on the calling thread: the head
/// of the answer, then each message of `messages` as it comes, then, once every sender of
/// `messages` is gone, the end of the stream. A stream whose page went away ends at the next
/// message.
///
/// The answer is written by hand ([`super::http::reply`] says why): an answer of `tiny_http`
/// whose body is a stream keeps the messages in its buffers until the body ends. Its body
/// comes in chunks, one per message, so that the browser is told where it ends, and a page
/// whose stream ended connects again.
pub(super) fn write(request: Request, messages: Receiver<String>) {
    let mut writer = request.into_writer();
    let head = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
                 Connection: close\r\nTransfer-Encoding: chunked\r\n\r\n";
    if writer.write_all(head).and_then(|()| writer.flush()).is_err() {
        return;
    }
    for message in messages {
        let chunk = format!("{:x}\r\n{message}\r\n", message.len());
        if writer.write_all(chunk.as_bytes()).and_then(|()| writer.flush()).is_err() {
            return;
        }
    }
    // The senders are gone, the server stopped: the last chunk, which ends the body.
    let _ = writer.write_all(b"0\r\n\r\n").and_then(|()| writer.flush());
}
