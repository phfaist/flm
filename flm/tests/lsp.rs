//! Tests of the command `flm lsp`, the language server, as an editor runs it: the program,
//! with the protocol's messages on its standard input and output (cargo feature `lsp`).
#![cfg(feature = "lsp")]

use std::io::{BufReader, Read};
use std::process::{Command, Stdio};

use lsp_server::{Message, Notification, Request, Response};
use serde_json::{Value, json};

/// Runs `flm lsp`, sends it `messages`, and closes its standard input. Returns the messages
/// it writes on standard output, which must hold nothing else, and its exit status.
fn talk(messages: Vec<Message>) -> (Vec<Message>, Option<i32>) {
    let mut server = Command::new(env!("CARGO_BIN_EXE_flm"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = server.stdin.take().unwrap();
    for message in messages {
        message.write(&mut stdin).unwrap();
    }
    drop(stdin);
    let mut stdout = BufReader::new(server.stdout.take().unwrap());
    let answers = std::iter::from_fn(|| Message::read(&mut stdout).unwrap()).collect();
    let mut rest = Vec::new();
    stdout.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty(), "{}", String::from_utf8_lossy(&rest));
    (answers, server.wait().unwrap().code())
}

/// The request `method` with the number `id`.
fn request(id: i32, method: &str, params: Value) -> Message {
    Request::new(id.into(), method.to_owned(), params).into()
}

/// The notification `method`, without parameters of its own.
fn notification(method: &str) -> Message {
    Notification::new(method.to_owned(), json!({})).into()
}

/// Checks that the server answers `initialize` and `shutdown`, and exits with 0 after
/// `shutdown` and `exit`, and with 1 when the session ends in another way: with `exit`
/// alone, or with the connection closed before `exit`, after `shutdown` or without it.
#[test]
fn the_exit_status_tells_whether_the_client_shut_the_server_down() {
    let start = || vec![request(1, "initialize", json!({"capabilities": {}})), notification("initialized")];

    let mut messages = start();
    messages.extend([request(2, "shutdown", Value::Null), notification("exit")]);
    let (answers, status) = talk(messages);
    let [Message::Response(initialized), Message::Response(shut_down)] = answers.as_slice() else {
        panic!("{answers:?}");
    };
    let result = |response: &Response| response.response_result.clone().unwrap();
    assert_eq!(initialized.id, 1.into());
    assert_eq!(result(initialized)["serverInfo"]["name"], "flm");
    assert!(result(initialized)["capabilities"].is_object());
    assert_eq!((&shut_down.id, result(shut_down)), (&2.into(), Value::Null));
    assert_eq!(status, Some(0));

    let mut messages = start();
    messages.push(notification("exit"));
    assert_eq!(talk(messages).1, Some(1));

    assert_eq!(talk(start()).1, Some(1));

    let mut messages = start();
    messages.push(request(2, "shutdown", Value::Null));
    assert_eq!(talk(messages).1, Some(1));
}
