use lsp_server::Message;
use serde_json::Value;
use std::{
    io::{BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

pub(super) fn serve(messages: &[Value]) -> Vec<Value> {
    serve_with(
        messages,
        Command::new(env!("CARGO_BIN_EXE_kataron")).arg("lsp"),
    )
}

pub(super) fn serve_with(messages: &[Value], command: &mut Command) -> Vec<Value> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for m in messages {
        write_message(&mut input, m);
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let mut data = out.stdout.as_slice();
    let mut msgs = vec![];
    while let Some(msg) = Message::read(&mut data).unwrap() {
        msgs.push(serde_json::to_value(msg).unwrap())
    }
    msgs
}

fn write_message(input: &mut impl Write, message: &Value) {
    let text = message.to_string();
    write!(input, "Content-Length: {}\r\n\r\n{}", text.len(), text).unwrap();
    input.flush().unwrap();
}

// Watch tests interleave real filesystem changes with protocol messages.
pub(super) struct Session {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Session {
    pub(super) fn start(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self { child, output }
    }

    pub(super) fn send(&mut self, mut message: Value) {
        message["jsonrpc"] = "2.0".into();
        write_message(self.child.stdin.as_mut().unwrap(), &message);
    }

    pub(super) fn receive(&mut self) -> Value {
        let message = Message::read(&mut self.output)
            .unwrap()
            .expect("server closed stdout");
        serde_json::to_value(message).unwrap()
    }

    pub(super) fn finish(mut self) {
        assert!(self.child.wait().unwrap().success());
    }
}
