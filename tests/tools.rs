use lsp_server::Message;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use url::Url;

fn serve(messages: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for m in messages {
        let text = m.to_string();
        write!(input, "Content-Length: {}\r\n\r\n{}", text.len(), text).unwrap();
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

#[test]
fn real_cli_and_lsp_agree_on_utf16_and_unsaved_edits() {
    let temp = std::env::temp_dir().join(format!("kataron-e2e-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    let path = temp.join("test.pl");
    let uri = Url::from_file_path(&path).unwrap().to_string();
    let prefix = "my $note = '水😀'; port(";
    let src = format!(
        "BEGIN {{ die 'must not run' }}\nsub port :T(Int -> Int) ($x) {{ $x }}\n{prefix}'bad');\n"
    );
    fs::write(&path, &src).unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_kataron-check"))
        .arg("--json")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(check.status.code(), Some(1));
    let cli: Value = serde_json::from_slice(&check.stdout).unwrap();
    let before = prefix.encode_utf16().count();
    assert_eq!(cli["errors"], 1, "{cli}");
    assert_eq!(cli["diagnostics"][0]["column"], before + 1);
    let pos = json!({"line":2,"character":before-3});
    let doc = json!({"uri":uri});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        json!({"id":2,"method":"textDocument/hover","params":{"textDocument":doc,"position":pos}}),
        json!({"id":3,"method":"textDocument/definition","params":{"textDocument":doc,"position":pos}}),
        json!({"id":4,"method":"textDocument/references","params":{"textDocument":doc,"position":pos,"context":{"includeDeclaration":true}}}),
        json!({"id":5,"method":"textDocument/rename","params":{"textDocument":doc,"position":pos,"newName":"port2"}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"range":{"start":{"line":2,"character":before},"end":{"line":2,"character":before+5}},"text":"42"}]}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":1},"contentChanges":[{"text":"!"}]}}),
        json!({"id":6,"method":"textDocument/documentSymbol","params":{"textDocument":doc}}),
        json!({"id":7,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut messages {
        msg["jsonrpc"] = json!("2.0")
    }
    let replies = serve(&messages);
    let result = |i: usize| &replies.iter().find(|v| v["id"] == i).unwrap()["result"];
    let ds: Vec<_> = replies
        .iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics")
        .map(|m| &m["params"])
        .collect();
    assert_eq!(ds.len(), 2, "{replies:?}");
    let d = &ds[0]["diagnostics"][0];
    assert_eq!(d["code"], cli["diagnostics"][0]["code"]);
    assert_eq!(d["range"]["start"], json!({"line":2,"character":before}));
    assert_eq!(ds[1]["diagnostics"], json!([]));
    assert!(
        result(2)["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("Int -> Int")
    );
    assert_eq!(result(3)["range"]["start"]["line"], 1);
    assert_eq!(result(4).as_array().unwrap().len(), 2);
    assert_eq!(result(5)["changes"][&uri].as_array().unwrap().len(), 2);
    assert!(result(6).as_array().unwrap().len() >= 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), src);
    fs::remove_file(path).unwrap();
    fs::remove_dir(temp).unwrap();
}
#[test]
fn perl_check_is_explicit_and_propagates_errors() {
    let path = std::env::temp_dir().join(format!("kataron-check-{}.pl", std::process::id()));
    for (expr, ok) in [("1", true), ("'bad'", false)] {
        fs::write(
            &path,
            format!("use v5.40; use Kataron -check; my $n :T(Int) = {expr};\n"),
        )
        .unwrap();
        let out = Command::new("perl")
            .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/blib/arch"))
            .arg("-Ilib")
            .arg("-c")
            .arg(&path)
            .env("KATARON_CHECK_BIN", env!("CARGO_BIN_EXE_kataron-check"))
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            ok,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if !ok {
            assert!(String::from_utf8_lossy(&out.stdout).contains("TypeMismatch"))
        }
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn unsaved_library_and_accessor_are_shared_by_the_server() {
    let temp = std::env::temp_dir().join(format!("kataron-adapter-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    fs::write(
        temp.join("kataron.rules.json"),
        include_bytes!("../kataron.rules.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&temp).unwrap().to_string();
    let url = |file: &str| Url::from_file_path(temp.join(file)).unwrap().to_string();
    let lib = url("NetworkTypes.pm");
    let class = url("Endpoint.pm");
    let app = url("app.pl");
    let types = include_str!("../example/extension/NetworkTypes.pm");
    let src =
        "use NetworkTypes qw(Port); my $e=Endpoint->new(port=>Port(80));\nmy $n :T(Int)=$e->port;";
    let open = |uri: &str, text: &str| json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"perl","version":1,"text":text}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":root}}),
        json!({"method":"initialized","params":{}}),
        open(&lib, types),
        open(&class, include_str!("../example/extension/Endpoint.pm")),
        open(&app, src),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":app},"position":{"line":1,"character":19}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":lib,"version":2},"contentChanges":[{"text":types.replace("= Int where","= Str where")}]}}),
        json!({"id":3,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut messages {
        msg["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    fs::remove_dir_all(temp).unwrap();
    let ds: Vec<_> = replies
        .iter()
        .filter(|r| r["params"]["uri"] == app)
        .map(|r| &r["params"]["diagnostics"])
        .collect();
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0], &json!([]));
    assert_eq!(ds[1][0]["code"], "TypeMismatch");
    assert_eq!(
        replies.iter().find(|r| r["id"] == 2).unwrap()["result"]["uri"],
        class
    );
}

#[test]
fn watched_rules_recheck_an_unsaved_buffer_without_running_perl() {
    let dir = std::env::temp_dir().join(format!("kataron-watch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let root = Url::from_directory_path(&dir).unwrap().to_string();
    let app = Url::from_file_path(dir.join("app.pl")).unwrap().to_string();
    let file = dir.join("kataron.rules.json");
    let model = Url::from_file_path(&file).unwrap().to_string();
    fs::write(
        dir.join("kataron.rules.pl"),
        "BEGIN { open my $fh,'>', 'executed'; die 'do not execute' }",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron-lsp"))
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut send = |mut msg: Value| {
        msg["jsonrpc"] = json!("2.0");
        let text = msg.to_string();
        write!(input, "Content-Length: {}\r\n\r\n{}", text.len(), text).unwrap();
        input.flush().unwrap();
    };
    let mut receive =
        || serde_json::to_value(Message::read(&mut output).unwrap().unwrap()).unwrap();
    send(json!({"id":1,"method":"initialize","params":{"rootUri":root,"capabilities":{}}}));
    assert_eq!(receive()["id"], 1);
    send(json!({"method":"initialized","params":{}}));
    assert_eq!(receive()["params"]["uri"], model);
    let text =
        "my $p :T(Int) = Local::Settings::setting('port'); Local::Settings::setting('host');";
    send(
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"languageId":"perl","text":text}}}),
    );
    assert_eq!(receive()["params"]["diagnostics"][0]["code"], "Unchecked");
    for (event, data, code) in [
        (1, Some(include_str!("../kataron.rules.json")), ""),
        (
            2,
            Some(
                r#"{"version":2,"rules":[{"name":"setting","head":["signature","Local::Settings","Str -> Str"],"body":[["call","Local::Settings::setting"]]}]}"#,
            ),
            "TypeMismatch",
        ),
        (2, Some("bad"), "Unchecked"),
        (3, None, "Unchecked"),
    ] {
        if let Some(data) = data {
            fs::write(&file, data).unwrap()
        } else {
            fs::remove_file(&file).unwrap()
        }
        send(
            json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":model,"type":event}]}}),
        );
        let status = receive();
        assert_eq!(status["params"]["uri"], model);
        if data == Some("bad") {
            assert_eq!(status["params"]["diagnostics"][0]["code"], "InvalidRules")
        } else {
            assert_eq!(status["params"]["diagnostics"], json!([]))
        }
        let diagnostics = receive();
        assert_eq!(diagnostics["params"]["uri"], app);
        assert_eq!(diagnostics["params"]["version"], 1);
        if code.is_empty() {
            assert_eq!(diagnostics["params"]["diagnostics"], json!([]));
            send(
                json!({"id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":app},"position":{"line":0,"character":29}}}),
            );
            assert!(
                receive()["result"]["contents"]["value"]
                    .as_str()
                    .unwrap()
                    .contains("Str -> Int")
            );
            send(
                json!({"id":4,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":app},"position":{"line":0,"character":44}}}),
            );
            assert!(
                receive()["result"]["signatures"][0]["label"]
                    .as_str()
                    .unwrap()
                    .contains("Str -> Int")
            );
        } else {
            assert_eq!(diagnostics["params"]["diagnostics"][0]["code"], code)
        }
    }
    send(json!({"id":3,"method":"shutdown","params":null}));
    assert_eq!(receive()["id"], 3);
    send(json!({"method":"exit","params":null}));
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(!dir.join("executed").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn recursive_rules_update_hover_and_diagnostics_on_unsaved_edits() {
    let temp = std::env::temp_dir().join(format!("kataron-recursive-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    fs::write(
        temp.join("kataron.rules.json"),
        include_bytes!("../kataron.rules.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&temp).unwrap().to_string();
    let uri = Url::from_file_path(temp.join("live.pl"))
        .unwrap()
        .to_string();
    let src = "my $x :T(Int?)=Local::Nested::first_leaf([[1]]);";
    let hover = |id| json!({"id":id,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":36}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":root}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        hover(2),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":src.replace("1","'abc'")}]}}),
        hover(3),
        json!({"id":4,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let result = |id: usize| {
        replies.iter().find(|v| v["id"] == id).unwrap()["result"]["contents"]["value"]
            .as_str()
            .unwrap()
    };
    assert!(result(2).contains("-> Int?"), "{replies:?}");
    assert!(result(3).contains("-> Str?"), "{replies:?}");
    let issues = |version: usize| {
        &replies
            .iter()
            .find(|v| v["params"]["uri"] == uri && v["params"]["version"] == version)
            .unwrap()["params"]["diagnostics"]
    };
    assert_eq!(issues(1), &json!([]));
    assert_eq!(issues(2)[0]["code"], "TypeMismatch");
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn hover_explains_a_constraint_and_removes_a_stale_derivation() {
    let uri = Url::from_file_path(std::env::temp_dir().join("proof-live.pl"))
        .unwrap()
        .to_string();
    let src = "sub f :T(a -> Num where a <: Num) ($x) { $x }\nf(1);";
    let hover = |id| json!({"id":id,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":0}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        hover(2),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":src.replace("f(1)","f('wrong')")}]}}),
        hover(3),
        json!({"id":4,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let result = |id: usize| {
        replies.iter().find(|v| v["id"] == id).unwrap()["result"]["contents"]["value"]
            .as_str()
            .unwrap()
    };
    assert!(result(2).contains("a -> Num ![] where a <: Num"));
    assert!(result(2).contains("Int <: Num  [integer]"), "{replies:?}");
    assert!(!result(3).contains("[integer]"));
    assert!(replies.iter().any(
        |m| m["params"]["version"] == 2 && m["params"]["diagnostics"][0]["code"] == "Unproven"
    ));
}

#[test]
fn editor_rechecks_implicit_parameters_and_type_applications() {
    let uri = Url::from_file_path(std::env::temp_dir().join("families.pl"))
        .unwrap()
        .to_string();
    let source = "use Kataron; data Result(a, e) = Ok(a) | Err(e);\nsub wrap :T(a -> Result(a, Str)) ($x) { Ok($x) }\nmy $r :T(Result(Int, Str))=wrap(42);";
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":source,"languageId":"perl"}}}),
        json!({"id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":5}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":source.replace("wrap(42)","wrap('wrong')")}]}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":source.replace("Result(a, Str)","Result(b, Str)")}]}}),
        json!({"id":3,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let details = replies.iter().find(|v| v["id"] == 2).unwrap()["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(details.contains("a -> main::Result(a, Str)"), "{details}");
    let issues = |version: usize| {
        &replies
            .iter()
            .find(|v| v["params"]["version"] == version)
            .unwrap()["params"]["diagnostics"]
    };
    assert_eq!(issues(1), &json!([]));
    assert_eq!(issues(2)[0]["code"], "TypeMismatch");
    assert_eq!(issues(3)[0]["code"], "InvalidSignature");
}

#[test]
fn editor_replaces_effect_evidence_on_unsaved_literal_change() {
    let dir = std::env::temp_dir().join(format!("kataron-effects-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("kataron.rules.json"),
        include_bytes!("../kataron.rules.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&dir).unwrap().to_string();
    let uri = Url::from_file_path(dir.join("app.pl")).unwrap().to_string();
    let src = "sub f :T(-> Int ![]) () { Service::lookup('remote') }";
    let hover = |id| json!({"id":id,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":33}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":root}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        hover(2),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":src.replace("remote","cached")}]}}),
        hover(3),
        json!({"id":4,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let detail = |id: usize| {
        replies.iter().find(|r| r["id"] == id).unwrap()["result"]["contents"]["value"]
            .as_str()
            .unwrap()
    };
    assert!(
        detail(2).contains("audit/remote") && detail(2).contains("![Audit, Network]"),
        "{replies:?}"
    );
    assert!(!detail(3).contains("Audit"));
    assert!(replies.iter().any(|r| r["params"]["version"] == 1
        && r["params"]["diagnostics"][0]["code"] == "EffectMismatch"));
    assert!(
        replies
            .iter()
            .any(|r| r["params"]["version"] == 2 && r["params"]["diagnostics"] == json!([]))
    );
    fs::remove_dir_all(dir).unwrap();
}
