use lsp_server::Message;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use url::Url;

fn serve(messages: &[Value]) -> Vec<Value> {
    serve_with(
        messages,
        Command::new(env!("CARGO_BIN_EXE_kataron")).arg("lsp"),
    )
}

fn serve_with(messages: &[Value], command: &mut Command) -> Vec<Value> {
    let mut child = command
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
        "BEGIN {{ die 'must not run' }}\nsub port[Pure]($x: Int): Int {{ $x }}\n{prefix}'bad');\n"
    );
    fs::write(&path, &src).unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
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
            .contains("(Int) -> Int")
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
fn cli_propagates_static_errors() {
    let path = std::env::temp_dir().join(format!("kataron-input-{}.pl", std::process::id()));
    for (expr, ok) in [("1", true), ("'bad'", false)] {
        fs::write(
            &path,
            format!("use v5.40; use Kataron; my $n: Int = {expr};\n"),
        )
        .unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("check")
            .arg(&path)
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
        include_bytes!("../example/extension/kataron.rules.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&temp).unwrap().to_string();
    let url = |file: &str| Url::from_file_path(temp.join(file)).unwrap().to_string();
    let lib = url("NetworkTypes.pm");
    let class = url("Endpoint.pm");
    let app = url("app.pl");
    let types = include_str!("../example/extension/NetworkTypes.pm");
    let src = "use NetworkTypes qw(Port); my $e=Endpoint->new(port=>80);\nmy $n: Int=$e->port;";
    let open = |uri: &str, text: &str| json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"perl","version":1,"text":text}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":root}}),
        json!({"method":"initialized","params":{}}),
        open(&lib, types),
        open(&class, include_str!("../example/extension/Endpoint.pm")),
        open(&app, src),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":app},"position":{"line":1,"character":19}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":lib,"version":2},"contentChanges":[{"text":types.replace("= Int { IsPort($_) }","= Str")}]}}),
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
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("lsp")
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
    let text = "my $p: Int = Local::Settings::setting('port'); Local::Settings::setting('host');";
    send(
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"languageId":"perl","text":text}}}),
    );
    assert_eq!(receive()["params"]["diagnostics"][0]["code"], "Unchecked");
    for (event, data, code) in [
        (
            1,
            Some(include_str!("../example/extension/kataron.rules.json")),
            "",
        ),
        (
            2,
            Some(
                r#"{"version":2,"rules":[{"name":"setting","head":["signature","Local::Settings","[Pure](Str) -> Str"],"body":[["call","Local::Settings::setting"]]}]}"#,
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
                    .contains("(Str) -> Int")
            );
            send(
                json!({"id":4,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":app},"position":{"line":0,"character":44}}}),
            );
            assert!(
                receive()["result"]["signatures"][0]["label"]
                    .as_str()
                    .unwrap()
                    .contains("(Str) -> Int")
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
        include_bytes!("../example/extension/kataron.rules.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&temp).unwrap().to_string();
    let uri = Url::from_file_path(temp.join("live.pl"))
        .unwrap()
        .to_string();
    let src = "my $x: Int | Undef=Local::Nested::first_leaf([[1]]);";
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
    assert!(result(2).contains("-> Int | Undef"), "{replies:?}");
    assert!(result(3).contains("-> Str | Undef"), "{replies:?}");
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
    let src = "sub f<T: Type>[Pure]($x: T): Num where IsSubtype<T, Num> { $x }\nf(1);";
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
    assert!(result(2).contains("(T) -> Num where IsSubtype<T, Num>"));
    assert!(
        result(2).contains("IsSubtype<Int, Num>  [integer]"),
        "{replies:?}"
    );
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
    let source = concat!(
        "use Kataron; ",
        include_str!("fixtures/packages/result.pl"),
        "\nsub wrap<A: Type>[Pure]($x: A): Result<A, Str> { Ok($x) }\nmy $r: Result<Int, Str>=wrap(42);"
    );
    let wrap_line = source[..source.find("sub wrap").unwrap()].lines().count();
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":source,"languageId":"perl"}}}),
        json!({"id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":wrap_line,"character":5}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":source.replace("wrap(42)","wrap('wrong')")}]}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":source.replace("Result<A, Str>","Result<B, Str>")}]}}),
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
    assert!(details.contains("(A) -> Err<Str> | Ok<A>"), "{details}");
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
        include_bytes!("../example/extension/kataron.rules.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&dir).unwrap().to_string();
    let uri = Url::from_file_path(dir.join("app.pl")).unwrap().to_string();
    let src = "sub f[Pure](): Int { Service::lookup('remote') }";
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
        detail(2).contains("audit/remote") && detail(2).contains("[Audit | Network]"),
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

#[test]
fn standalone_project_matches_ci_after_unsaved_and_external_edits() {
    let dir = std::env::temp_dir().join(format!("kataron-local-{}", std::process::id()));
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::create_dir_all(dir.join("t")).unwrap();
    let url = |path: &std::path::Path| Url::from_file_path(path).unwrap().to_string();
    let root = url(&dir);
    let path = dir.join("t/local.t");
    let lib = dir.join("lib/Model.pm");
    let app = url(&path);
    let module = url(&lib);
    let td = json!({"uri":app});
    let src = "use Model qw(row pair);\nmy $note='😀'; my $r=row(); my $x=$r->{typo};\nmy ($k,$v)=pair();";
    let good = src.replace("typo", "name");
    let original =
        "package Model; sub row () { +{ name => 'Ada' } } sub pair () { return (42, 'Ada') } 1;";
    fs::write(&lib, original).unwrap();
    fs::write(&path, src).unwrap();
    let cli = || {
        let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("check")
            .current_dir(&dir)
            .args(["--json", "--types"])
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let before = cli();
    assert_eq!(before["files"], 2);
    assert_eq!(before["errors"], 1, "{before}");
    let issue = &before["diagnostics"][0];
    assert_eq!(issue["code"], "UnknownField");
    let col = |s: &str| {
        src.lines()
            .nth(1)
            .unwrap()
            .split_once(s)
            .unwrap()
            .0
            .encode_utf16()
            .count()
    };
    let offset = col("typo");
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"rootUri":root,"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"languageId":"perl","version":1,"text":src}}}),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":td,"position":{"line":1,"character":col("row")+1}}}),
        json!({"id":3,"method":"textDocument/hover","params":{"textDocument":td,"position":{"line":2,"character":6}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":app,"version":2},"contentChanges":[{"range":{"start":{"line":1,"character":offset},"end":{"line":1,"character":offset+4}},"text":"name"}]}}),
        json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":module,"type":2}]}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":module,"languageId":"perl","version":1,"text":original.replace("name","id")}}}),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":module}}}),
        json!({"id":4,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut msgs {
        m["jsonrpc"] = json!("2.0")
    }
    let replies = serve(&msgs);
    let ds = replies
        .iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == app)
        .map(|m| &m["params"]["diagnostics"])
        .collect::<Vec<_>>();
    assert_eq!(ds.len(), 5, "{replies:?}");
    assert_eq!(ds[0][0]["message"], issue["message"]);
    assert_eq!(
        ds[0][0]["range"]["start"]["character"].as_u64().unwrap() + 1,
        issue["column"]
    );
    assert_eq!(
        ds[0][0]["range"]["end"]["character"].as_u64().unwrap() + 1,
        issue["endColumn"]
    );
    for i in [1, 2, 4] {
        assert_eq!(ds[i], &json!([]))
    }
    assert_eq!(ds[3][0]["code"], "UnknownField");
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert_eq!(result(2)["uri"], module);
    assert_eq!(result(3)["contents"]["value"], "$k: Int");
    assert_eq!(fs::read_to_string(&path).unwrap(), src);
    fs::write(&path, good).unwrap();
    assert_eq!(cli()["diagnostics"], *ds[4]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn standalone_type_navigation_and_nested_arguments() {
    let path = std::env::temp_dir().join(format!("kataron-symbols-{}.pl", std::process::id()));
    let uri = Url::from_file_path(path).unwrap().to_string();
    let text = "def User: Type = +{ name: Str, id: Int };\nmy $u: User = +{ name=>'x', id=>2 };\nsub show[Pure]($s: Str, $n: Int): Str { $s }\nshow(join(',', 'x', 'y'), $u->{id});";
    let td = json!({"uri":uri});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"text":text,"languageId":"perl","version":1}}}),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":td,"position":{"line":1,"character":8}}}),
        json!({"id":3,"method":"textDocument/signatureHelp","params":{"textDocument":td,"position":{"line":3,"character":26}}}),
        json!({"id":4,"method":"textDocument/completion","params":{"textDocument":td,"position":{"line":3,"character":31}}}),
        json!({"id":5,"method":"textDocument/rename","params":{"textDocument":td,"position":{"line":0,"character":5},"newName":"Account"}}),
        json!({"id":6,"method":"textDocument/inlayHint","params":{"textDocument":td}}),
        json!({"id":7,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut messages {
        msg["jsonrpc"] = json!("2.0")
    }
    let replies = serve(&messages);
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert_eq!(result(2)["range"]["start"], json!({"line":0,"character":4}));
    assert_eq!(result(3)["activeParameter"], 1);
    assert_eq!(
        result(3)["signatures"][0]["label"],
        "show: [Pure](Str, Int) -> Str"
    );
    assert!(
        result(4)
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["label"] == "name" && v["detail"] == "Str"),
        "{replies:?}"
    );
    assert_eq!(result(5)["changes"][&uri].as_array().unwrap().len(), 2);
    assert_eq!(result(6), &json!([]));
}

#[test]
fn standalone_type_rename_covers_module_and_clients() {
    let dir = std::env::temp_dir().join(format!("kataron-import-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let lib = dir.join("Types.pm");
    let app = dir.join("main.pl");
    fs::write(
        &lib,
        "package Types; our @EXPORT_OK = qw(Id); def Id: Type = Int; 1;",
    )
    .unwrap();
    let text = "use Types qw(Id);\nmy $x: Id = 1;\nmy $y: Types::Id = $x;";
    fs::write(&app, text).unwrap();
    let uri = |path: &std::path::Path| Url::from_file_path(path).unwrap().to_string();
    let td = json!({"uri":uri(&app)});
    let pos = json!({"line":1,"character":8});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"rootUri":uri(&dir),"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri(&app),"text":text,"languageId":"perl","version":1}}}),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":td,"position":pos}}),
        json!({"id":3,"method":"textDocument/rename","params":{"textDocument":td,"position":pos,"newName":"UserId"}}),
        json!({"id":4,"method":"textDocument/completion","params":{"textDocument":td,"position":pos}}),
        json!({"id":5,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut messages {
        msg["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    fs::remove_dir_all(&dir).unwrap();
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert_eq!(result(2)["uri"], uri(&lib));
    let changes = &result(3)["changes"];
    assert_eq!(changes[uri(&lib)].as_array().unwrap().len(), 2);
    let edits = changes[uri(&app)].as_array().unwrap();
    assert_eq!(edits.len(), 3);
    assert!(edits.iter().any(|e| e["newText"] == "Types::UserId"));
    assert!(
        result(4)
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["label"] == "Id" && c["detail"] == "Int")
    );
}

#[test]
fn standalone_gradual_cli_preserves_unknowns() {
    for strict in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kataron"));
        cmd.arg("check");
        if strict {
            cmd.arg("--strict");
        }
        let mut child = cmd
            .args(["--no-project-rules", "--types", "--json", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"my $n: Int = external(); my $copy = $n; my $known = 1;")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(i32::from(strict)));
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(r["types"][1]["type"], "Unchecked");
        assert_eq!(r["types"][2]["type"], "Int");
        assert_eq!(r["unchecked"], 2);
        assert_eq!(r["errors"], if strict { 2 } else { 0 });
    }
}
#[test]
fn standalone_generic_scope_formatting_and_color() {
    let path = std::env::temp_dir().join(format!("kataron-edit-{}.pl", std::process::id()));
    let uri = Url::from_file_path(path).unwrap().to_string();
    let text = "sub id<T:Type>($item:T):T { $item }\nsub second<T:Type>($other:T):T { $other }";
    let td = json!({"uri":uri});
    let mut m = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"text":text,"languageId":"perl","version":1}}}),
        json!({"id":2,"method":"textDocument/rename","params":{"textDocument":td,"position":{"line":0,"character":7},"newName":"A"}}),
        json!({"id":3,"method":"textDocument/formatting","params":{"textDocument":td}}),
        json!({"id":4,"method":"textDocument/semanticTokens/full","params":{"textDocument":td}}),
        json!({"id":5,"method":"textDocument/completion","params":{"textDocument":td,"position":{"line":1,"character":31}}}),
        json!({"id":6,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut m {
        msg["jsonrpc"] = json!("2.0")
    }
    let replies = serve(&m);
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert_eq!(result(2)["changes"][&uri].as_array().unwrap().len(), 3);
    assert!(
        result(3)[0]["newText"]
            .as_str()
            .unwrap()
            .contains("<T: Type>")
    );
    assert!(result(4)["data"].as_array().unwrap().len() >= 30);
    assert!(
        !result(5)
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["label"] == "$item")
    );
}

#[test]
fn editor_rechecks_proofs_and_import_flags_without_executing_the_file() {
    let uri = Url::from_file_path(std::env::temp_dir().join("kataron-logic.pl"))
        .unwrap()
        .to_string();
    let source = include_str!("../example/proofs/logic.pl");
    let src = |flags: &str| {
        source.replace(
            "use Kataron;",
            &format!("use Kataron {flags};\nBEGIN {{ die 'must not run' }}"),
        )
    };
    let change = |version: usize, text: String| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src("qw(:check :runtime)"),"languageId":"perl"}}}),
        change(
            2,
            src("':check'").replace("Implies<TreeOK<Bool>", "Implies<TreeOK<Str>"),
        ),
        change(3, src("':runtime'")),
        change(4, src("qw(:check :typo)")),
        change(5, src("':check', ':runtime'")),
        change(6, src("':runtime'").replace("$k->($y, $x)", "$k->($x, $y)")),
        change(7, src("qw(:runtime :check)")),
        json!({"id":2,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let expected = [
        None,
        Some("Unproven"),
        None,
        Some("Syntax"),
        None,
        Some("InvalidType"),
        None,
    ];
    for (i, code) in expected.into_iter().enumerate() {
        let msg = replies
            .iter()
            .find(|m| {
                m["method"] == "textDocument/publishDiagnostics" && m["params"]["version"] == i + 1
            })
            .unwrap();
        let diagnostics = msg["params"]["diagnostics"].as_array().unwrap();
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d["code"].as_str().unwrap())
                .collect::<Vec<_>>(),
            code.into_iter().collect::<Vec<_>>(),
            "version {} {diagnostics:?}",
            i + 1
        );
    }
}

#[test]
fn latin1_pod_after_end_is_static_only() {
    let path = std::env::temp_dir().join(format!("kataron-pod-{}.pm", std::process::id()));
    fs::write(&path,b"package Sample; sub answer { 42 }\n__END__\n=head1 NAME\n\n=encoding ISO8859-1\n\nBj\xf8rn\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kataron"))
            .args(args)
            .arg(&path)
            .output()
            .unwrap()
    };
    let out = run(&["check", "--types"]);
    assert!(out.status.success(), "{:?}", out.stderr);
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("answer: [Pure]() -> Int")
    );
    assert!(!run(&["fmt"]).status.success());
    assert!(!run(&["emit"]).status.success());
    fs::write(
        &path,
        b"my $x = <<'TEXT';\n__END__\n=encoding ISO8859-1\nTEXT\nmy $s = '\xff';\n",
    )
    .unwrap();
    assert!(!run(&["check", "--types"]).status.success());
    fs::write(&path, b"__DATA__\n=encoding ISO8859-1\n\xff").unwrap();
    assert!(!run(&["check", "--types"]).status.success());
    fs::remove_file(path).unwrap();
}

#[test]
fn guarded_parameter_evidence_is_shared_by_cli_and_hover() {
    let src = r#"sub read_key { my ($key)=@_; if(ref $key eq 'ARRAY'){return 0;} if($key =~ /^-?\d+$/){return $key+1;} return $key; }"#;
    let uri = "file:///tmp/kataron-guards.pl";
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args(["--types", "--strict", "--json", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(src.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let cli: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(out.status.success(), "{cli}");
    assert_eq!(cli["unchecked"], 0);
    let key = cli["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "$key")
        .unwrap();
    assert_eq!(key["type"], "Unchecked");
    assert_eq!(
        key["guardedUses"],
        json!(["ref eq ARRAY", "signed decimal"])
    );
    let replies = serve(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":src.find("$key").unwrap()+1}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}),
        json!({"jsonrpc":"2.0","method":"exit","params":null}),
    ]);
    let hover = &replies.iter().find(|v| v["id"] == 2).unwrap()["result"];
    assert!(
        hover
            .to_string()
            .contains("guarded uses: ref eq ARRAY, signed decimal"),
        "{hover}"
    );
}

#[test]
fn daily_json_hover_and_edits_use_the_same_shape() {
    let src = include_str!("fixtures/daily/config.pl");
    let uri = "file:///tmp/kataron-daily-json.pl";
    let line = src.lines().position(|s| s.contains("my $data")).unwrap();
    let replies = serve(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":4}}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":src.replace("->{items}","->{unknown}")}]}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":src}]}}),
        json!({"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}),
        json!({"jsonrpc":"2.0","method":"exit","params":null}),
    ]);
    let hover = &replies.iter().find(|v| v["id"] == 2).unwrap()["result"];
    assert!(
        hover.to_string().contains("items: ArrayRef<Int>"),
        "{hover}"
    );
    let updates: Vec<_> = replies
        .iter()
        .filter(|v| v["method"] == "textDocument/publishDiagnostics")
        .map(|v| {
            v["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["code"].clone())
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(updates, [vec![], vec![json!("UnknownField")], vec![]]);
}

#[test]
fn quick_fix_edits_only_the_current_misspelled_key() {
    let uri = "file:///tmp/shop-checkout-fix.pl";
    let src = "my $r = +{ price => 42 }; my $tag = '🍵'; my $n = $r->{'prcie'};";
    let col = src.split_once("prcie").unwrap().0.encode_utf16().count();
    let pos = json!({"line":0,"character":col+1});
    let action = |id, kind| json!({"jsonrpc":"2.0","id":id,"method":"textDocument/codeAction","params":{"textDocument":{"uri":uri},"range":{"start":pos,"end":pos},"context":{"diagnostics":[],"only":[kind]}}});
    let replies = serve(&[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        action(2, "quickfix"),
        action(3, "refactor"),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":src.replace("prcie","price")}]}}),
        action(4, "quickfix"),
        json!({"jsonrpc":"2.0","id":5,"method":"shutdown","params":null}),
        json!({"jsonrpc":"2.0","method":"exit","params":null}),
    ]);
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert_eq!(
        result(2)[0]["edit"]["changes"][uri],
        json!([{"range":{"start":{"line":0,"character":col},"end":{"line":0,"character":col+5}},"newText":"price"}]),
        "{replies:?}"
    );
    assert_eq!(result(3), &json!([]));
    assert_eq!(result(4), &json!([]));
}

#[test]
fn nested_hover_and_inlay_hints_follow_the_selected_field() {
    let root = fs::canonicalize("example/checkout").unwrap();
    let uri = Url::from_file_path(root.join("receipt.pl"))
        .unwrap()
        .to_string();
    let doc = json!({"uri":uri});
    let src = include_str!("../example/checkout/receipt.pl");
    let (line, text) = src
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("my $price ="))
        .unwrap();
    let col = |s: &str| text.find(s).unwrap();
    let pos = |n| json!({"line":line,"character":n});
    let hover = |id, at| json!({"id":id,"method":"textDocument/hover","params":{"textDocument":doc,"position":pos(at)}});
    let hints =
        |id| json!({"id":id,"method":"textDocument/inlayHint","params":{"textDocument":doc}});
    let edit = |version, value| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":value}]}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":Url::from_directory_path(root).unwrap().as_str()}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        hover(2, col("{item}") + 2),
        hover(3, col("{price}") + 2),
        hover(4, col("$price") + 1),
        hints(5),
        edit(2, src.replace("{item}{price}", "{item}{sku}")),
        hover(6, col("{price}") + 2),
        hover(7, col("$price") + 1),
        hints(8),
        edit(3, src.into()),
        hints(9),
        json!({"id":10,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    for (id, site, ty) in [
        (2, "$order->{item}", "+{ price: Int, sku: Str, stock: Int }"),
        (3, "$order->{item}{price}", "Int"),
        (4, "$price", "$price: Int"),
        (6, "$order->{item}{sku}", "Str"),
        (7, "$price", "$price: Str"),
    ] {
        let start = col(site.split('{').next().unwrap());
        assert_eq!(result(id)["contents"]["value"], ty, "{site}");
        assert_eq!(
            result(id)["range"],
            json!({"start":pos(start),"end":pos(start+site.len())}),
            "{site}"
        );
    }
    for (id, expected) in [(5, ": Int"), (8, ": Str"), (9, ": Int")] {
        let hint = result(id)
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["position"] == pos(col("$price") + 6))
            .unwrap();
        assert_eq!(hint["label"], expected);
    }
    let published: Vec<_> = replies
        .iter()
        .filter(|r| {
            r["method"] == "textDocument/publishDiagnostics"
                && r["params"]["uri"] == uri
                && r["params"]["version"].is_number()
        })
        .map(|r| &r["params"]["diagnostics"])
        .collect();
    assert_eq!(published.len(), 3);
    assert_eq!(published[0], &json!([]));
    assert_eq!(published[1][0]["code"], "TypeMismatch");
    assert_eq!(published[1][0]["range"]["start"]["line"], line + 1);
    assert_eq!(published[2], &json!([]));
}

#[test]
fn semantic_tokens_follow_utf16_ranges_and_incremental_edits() {
    let uri = Url::from_file_path(std::env::temp_dir().join("kataron-color.pl"))
        .unwrap()
        .to_string();
    let td = json!({"uri":uri});
    let prefix = "茶🍵\"; say $item->{";
    let src = format!("my $s = \"line one\r\n{prefix}price}};\r\n");
    let start = prefix.encode_utf16().count();
    let range = json!({"start":{"line":1,"character":start},"end":{"line":1,"character":start+5}});
    let mut m = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"text":src,"languageId":"perl","version":1}}}),
        json!({"id":2,"method":"textDocument/semanticTokens/full","params":{"textDocument":td}}),
        json!({"id":3,"method":"textDocument/semanticTokens/range","params":{"textDocument":td,"range":range}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"range":range,"text":"$key"}]}}),
        json!({"id":4,"method":"textDocument/semanticTokens/range","params":{"textDocument":td,"range":range}}),
        json!({"id":5,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut m {
        msg["jsonrpc"] = json!("2.0")
    }
    let replies = serve(&m);
    let result = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    let provider = &result(1)["capabilities"]["semanticTokensProvider"];
    assert_eq!(provider["range"], true);
    let legend = &provider["legend"];
    assert_eq!(
        legend["tokenModifiers"],
        json!(["declaration", "defaultLibrary"])
    );
    let kind = |name: &str| {
        legend["tokenTypes"]
            .as_array()
            .unwrap()
            .iter()
            .position(|k| k == name)
            .unwrap()
    };
    assert_eq!(result(3)["data"], json!([1, start, 5, kind("property"), 0]));
    assert_eq!(result(4)["data"], json!([1, start, 4, kind("variable"), 0]));
    let mut pos = (0, 0);
    let mut end = (0, 0);
    let data: Vec<usize> = serde_json::from_value(result(2)["data"].clone()).unwrap();
    let mut seen = vec![];
    let (tokens, rest) = data.as_chunks::<5>();
    assert!(rest.is_empty());
    for [dy, dx, n, k, flags] in tokens {
        pos = (pos.0 + dy, if *dy > 0 { *dx } else { pos.1 + dx });
        assert!(pos >= end && *n > 0);
        end = (pos.0, pos.1 + n);
        let line = src
            .lines()
            .nth(pos.0)
            .unwrap()
            .encode_utf16()
            .collect::<Vec<_>>();
        seen.push((String::from_utf16(&line[pos.1..end.1]).unwrap(), *k, *flags));
    }
    assert!(seen.contains(&("茶🍵\"".into(), kind("string"), 0)));
    assert!(seen.contains(&("say".into(), kind("function"), 2)));
    assert!(seen.contains(&("price".into(), kind("property"), 0)));
}

#[test]
fn field_operations_follow_identity_across_modules_and_unsaved_edits() {
    let root = fs::canonicalize("example/checkout").unwrap();
    let uri = Url::from_file_path(root.join("receipt.pl"))
        .unwrap()
        .to_string();
    let src = include_str!("../example/checkout/receipt.pl");
    let doc = json!({"uri":uri});
    let line = src.lines().nth(11).unwrap();
    let pos = json!({"line":11,"character":line.find("{price}").unwrap()+2});
    let edit = |version, text: String| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]}});
    let rename = |id, name: &str| json!({"id":id,"method":"textDocument/rename","params":{"textDocument":doc,"position":pos,"newName":name}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":Url::from_directory_path(&root).unwrap().as_str()}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        json!({"id":2,"method":"textDocument/completion","params":{"textDocument":doc,"position":pos}}),
        json!({"id":3,"method":"textDocument/references","params":{"textDocument":doc,"position":pos,"context":{"includeDeclaration":false}}}),
        json!({"id":4,"method":"textDocument/inlayHint","params":{"textDocument":doc}}),
        rename(5, "stock"),
        edit(
            2,
            format!("{src}\nmy $extra=+{{price=>4}}; my $p=$extra->{{price}};\n"),
        ),
        rename(6, "cents"),
        edit(3, format!("{src}\nmy $key=shift; my $p=$item->{{$key}};\n")),
        rename(7, "cents"),
        json!({"id":8,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    let response = |id: i32| replies.iter().find(|r| r["id"] == id).unwrap();
    let items = response(2)["result"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert!(
        items
            .iter()
            .any(|x| x["label"] == "price" && x["detail"] == "Int")
    );
    assert_eq!(response(3)["result"].as_array().unwrap().len(), 2);
    assert!(
        response(4)["result"]
            .to_string()
            .contains("$order->{item}{price}: Int")
    );
    for id in [5, 7] {
        assert_eq!(response(id)["error"]["code"], -32602);
    }
    let changes = response(6)["result"]["changes"].as_object().unwrap();
    assert_eq!(changes.len(), 4);
    assert_eq!(changes[&uri].as_array().unwrap().len(), 2);
    let mut w = kataron::Workspace::default();
    kataron_project::load(&mut w, &root).unwrap();
    for (file, edits) in changes {
        let path = Url::parse(file).unwrap().to_file_path().unwrap();
        let mut text = fs::read_to_string(&path).unwrap();
        let mut edits = edits.as_array().unwrap().clone();
        edits.sort_by_key(|e| std::cmp::Reverse(e["range"]["start"]["line"].as_u64().unwrap()));
        for edit in edits {
            let p = &edit["range"]["start"];
            let offset = w.docs[path.to_str().unwrap()]
                .offset(
                    p["line"].as_u64().unwrap() as usize,
                    p["character"].as_u64().unwrap() as usize,
                )
                .unwrap();
            assert_eq!(&text[offset..offset + 5], "price");
            text.replace_range(offset..offset + 5, "cents");
        }
        w.insert(path.to_str().unwrap(), text);
    }
    for r in w.analyze().values() {
        assert!(r.issues().is_empty(), "{:?}", r.issues());
    }
}

#[test]
fn hover_shows_object_identity_and_open_call_requirements() {
    let uri = "file:///tmp/kataron-dispatch.pl";
    let src = "use HTTP::Request::Common qw(GET);\nmy $req=GET('https://example.test');\nsub show { my $obj=shift; $obj->method }\nmy $value=show($req);\n";
    let hover = |id, line, character| json!({"id":id,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}});
    let mut messages = [
        json!({"id":1,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":src,"languageId":"perl"}}}),
        hover(2, 1, 4),
        hover(3, 2, 5),
        hover(5, 3, 5),
        json!({"id":4,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut messages {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&messages);
    for (id, want) in [
        (2, "dispatch class: HTTP::Request"),
        (3, "requires calls: arg 1: method/0"),
        (3, "result path: arg 1 -> method/0"),
        (5, "$value: Str"),
    ] {
        let reply = replies.iter().find(|r| r["id"] == id).unwrap();
        assert!(reply["result"].to_string().contains(want), "{reply}");
    }
}

#[test]
fn cli_reports_conditional_types_separately_from_diagnostics() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args(["--types", "--json", "--no-project-rules", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            br#"
use HTTP::Request::Common qw(GET);
my $req = GET('https://example.test');
sub verb { my $r = shift; $r->method }
my $value = verb($req);
"#,
        )
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    let decl = |name: &str| {
        report["types"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap()
    };
    assert_eq!(decl("$req")["dispatchClass"], "HTTP::Request");
    assert_eq!(decl("verb")["requiresCalls"], json!(["arg 1: method/0"]));
    assert_eq!(decl("$value")["type"], "Str");
    assert_eq!(decl("verb")["resultPath"], "arg 1 -> method/0");
    assert_eq!(report["unchecked"], 0);
}

#[test]
fn interface_definition_and_unsaved_edits_follow_the_project() {
    interface_session(true);
    interface_session(false);
}

fn interface_session(project: bool) {
    let dir = std::env::temp_dir().join(format!("kataron-pt-{}-{project}", std::process::id()));
    fs::create_dir_all(dir.join("types")).unwrap();
    let root = project.then(|| Url::from_directory_path(&dir).unwrap().to_string());
    let file = dir.join(if project {
        "types/Catalog.pt"
    } else {
        "app.pt"
    });
    let original = "package Catalog; sub price(): Int;";
    fs::write(&file, original).unwrap();
    let api = Url::from_file_path(&file).unwrap().to_string();
    let app = Url::from_file_path(dir.join("app.pl")).unwrap().to_string();
    let src = "my $p: Int=Catalog::price();";
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":root}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"languageId":"perl","text":src}}}),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":app},"position":{"line":0,"character":21}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":api,"version":1,"languageId":"perl","text":original.replace("Int","Str")}}}),
        json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":api,"type":2}]}}),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":api}}}),
        json!({"id":3,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for msg in &mut msgs {
        msg["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&msgs);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        replies.iter().find(|r| r["id"] == 2).unwrap()["result"]["uri"],
        api
    );
    let ds: Vec<_> = replies
        .iter()
        .filter(|r| r["params"]["uri"] == app)
        .map(|r| &r["params"]["diagnostics"])
        .collect();
    assert_eq!(ds.len(), 4, "{ds:?}");
    assert_eq!(ds[0], &json!([]));
    assert_eq!(ds[1][0]["code"], "TypeMismatch");
    assert_eq!(ds[2], ds[1]);
    assert_eq!(ds[3], &json!([]));
}

#[test]
fn installed_declarations_follow_unsaved_imports_and_path_changes() {
    let dir = std::env::temp_dir().join(format!("kataron-perl-lsp-{}", std::process::id()));
    let root = dir.join("app");
    let site = dir.join("site");
    let vendor = dir.join("other");
    for path in [&root, &site, &vendor] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(
        site.join("Catalog.pt"),
        "package Catalog; def Item: Type = +{amount: Int}; sub item(): Item; sub price(): Int;",
    )
    .unwrap();
    fs::write(
        vendor.join("Catalog.pt"),
        "package Catalog; def Item: Type = +{amount: Int}; sub item(): Item; sub price(): Str;",
    )
    .unwrap();
    let app = root.join("app.pl");
    fs::write(&app, "1;").unwrap();
    let url = |p: &std::path::Path| {
        Url::from_file_path(p.canonicalize().unwrap())
            .unwrap()
            .to_string()
    };
    let src = "use Catalog (); my $p: Int=Catalog::price(); my $item=Catalog::item(); my $cost=$item->{amount};";
    let field = json!({"line":0,"character":src.find("amount").unwrap()+1});
    let edit = |version, text: &str| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":url(&app),"version":version},"contentChanges":[{"text":text}]}});
    let definition = |id| json!({"id":id,"method":"textDocument/definition","params":{"textDocument":{"uri":url(&app)},"position":{"line":0,"character":src.find("price").unwrap()+1}}});
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":url(&root)}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":url(&app),"version":1,"languageId":"perl","text":src}}}),
        definition(2),
        json!({"id":6,"method":"textDocument/definition","params":{"textDocument":{"uri":url(&app)},"position":field}}),
        json!({"id":7,"method":"textDocument/rename","params":{"textDocument":{"uri":url(&app)},"position":field,"newName":"cost"}}),
        json!({"id":5,"method":"textDocument/rename","params":{"textDocument":{"uri":url(&app)},"position":{"line":0,"character":src.find("price").unwrap()+1},"newName":"cost"}}),
        edit(2, &format!("use lib '../other'; {src}")),
        edit(3, src),
        definition(3),
        edit(4, "my $p: Int=Catalog::price();"),
        json!({"id":4,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for message in &mut msgs {
        message["jsonrpc"] = json!("2.0");
    }
    let responses = serve_with(
        &msgs,
        Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("lsp")
            .env("PERL5LIB", &site),
    );
    assert_eq!(
        responses.iter().find(|r| r["id"] == 5).unwrap()["error"]["code"],
        -32602
    );
    let sites = &responses.iter().find(|r| r["id"] == 6).unwrap()["result"];
    assert_eq!(sites[0]["uri"], url(&site.join("Catalog.pt")));
    let rejected = responses.iter().find(|r| r["id"] == 7).unwrap();
    assert_eq!(
        rejected["error"]["message"],
        "rename would modify an installed declaration"
    );
    assert!(rejected["result"].is_null());
    for id in [2, 3] {
        assert_eq!(
            responses.iter().find(|r| r["id"] == id).unwrap()["result"]["uri"],
            url(&site.join("Catalog.pt"))
        );
    }
    let diags: Vec<_> = responses
        .iter()
        .filter(|r| r["params"]["uri"] == url(&app))
        .map(|r| &r["params"]["diagnostics"])
        .collect();
    assert_eq!(diags.len(), 4);
    assert_eq!(diags[0], &json!([]));
    assert_eq!(diags[1][0]["code"], "TypeMismatch", "{diags:?}");
    assert_eq!(diags[2], &json!([]));
    assert_eq!(diags[3][0]["code"], "Unchecked", "{diags:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn watched_providers_follow_misses_precedence_and_recreation() {
    use std::io::BufReader;
    let dir = std::env::temp_dir().join(format!("kataron-watch-providers-{}", std::process::id()));
    let root = dir.join("app");
    let high = dir.join("first");
    let low = dir.join("second");
    for d in [&root, &high, &low] {
        fs::create_dir_all(d).unwrap();
    }
    let app = root.join("order.pl");
    let src = "use Pricing;\nmy $price = Pricing::unit();\nmy $total: Int = $price;";
    fs::write(&app, src).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("lsp")
        .env("PERL5LIB", std::env::join_paths([&high, &low]).unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let url = |p: &std::path::Path| Url::from_file_path(p).unwrap().to_string();
    let mut send = |mut msg: Value| {
        msg["jsonrpc"] = json!("2.0");
        let text = msg.to_string();
        write!(input, "Content-Length: {}\r\n\r\n{}", text.len(), text).unwrap();
    };
    let mut receive =
        || serde_json::to_value(Message::read(&mut output).unwrap().unwrap()).unwrap();
    send(
        json!({"id":1,"method":"initialize","params":{"rootUri":url(&root),"capabilities":{"workspace":{"didChangeWatchedFiles":{"dynamicRegistration":true,"relativePatternSupport":true}}}}}),
    );
    assert_eq!(receive()["id"], 1);
    send(json!({"method":"initialized","params":{}}));
    send(
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":url(&app),"version":1,"text":src}}}),
    );
    let mut registered = false;
    let mut verify = |id: i32, change: Option<(&std::path::Path, i32)>, ty: &str| {
        if let Some((path, event)) = change {
            send(
                json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":url(path),"type":event}]}}),
            );
        }
        send(
            json!({"method":"textDocument/hover","id":id,"params":{"textDocument":{"uri":url(&app)},"position":{"line":1,"character":5}}}),
        );
        let mut diagnostics = None;
        loop {
            let msg = receive();
            if msg["method"] == "client/registerCapability"
                || msg["method"] == "client/unregisterCapability"
            {
                registered |= msg["params"]["registrations"][0]["registerOptions"]["watchers"]
                    .as_array()
                    .is_some_and(|w| {
                        w.iter().any(|v| {
                            v["globPattern"]["baseUri"] == url(&high)
                                && v["globPattern"]["pattern"] == "Pricing.pt"
                        })
                    });
                send(json!({"id":msg["id"],"result":null}));
            } else if msg["id"] == id {
                assert_eq!(
                    msg["result"]["contents"]["value"],
                    format!("$price: {ty}"),
                    "{msg}"
                );
                break;
            } else if msg["params"]["uri"] == url(&app) {
                diagnostics = Some(msg["params"]["diagnostics"].clone());
            }
        }
        let issues = diagnostics.expect("republished diagnostics");
        match ty {
            "Int" => assert_eq!(issues, json!([])),
            "Str" => assert_eq!(issues[0]["code"], "TypeMismatch"),
            _ => assert_eq!(issues[0]["code"], "Unchecked"),
        }
    };
    let a = high.join("Pricing.pt");
    let b = low.join("Pricing.pt");
    verify(2, None, "Unchecked");
    fs::write(&b, "package Pricing; sub unit(): Str;").unwrap();
    verify(3, Some((&b, 1)), "Str");
    fs::write(&a, "package Pricing; sub unit(): Int;").unwrap();
    verify(4, Some((&a, 1)), "Int");
    fs::remove_file(&a).unwrap();
    verify(5, Some((&a, 3)), "Str");
    fs::remove_file(&b).unwrap();
    verify(6, Some((&b, 3)), "Unchecked");
    fs::write(&a, "package Pricing; sub unit(): Str;").unwrap();
    verify(7, Some((&a, 1)), "Str");
    let lock = root.join("kataron.interfaces.lock");
    let pinned = root.join(".kataron/interfaces/Shop/1.0");
    fs::create_dir_all(&pinned).unwrap();
    fs::write(
        pinned.join("Pricing.pt"),
        "package Pricing; sub unit(): Int;",
    )
    .unwrap();
    fs::write(&lock, "Pricing Shop 1.0").unwrap();
    verify(8, Some((&lock, 1)), "Int");
    fs::write(&lock, "Pricing Shop 2.0").unwrap();
    verify(9, Some((&lock, 2)), "Unchecked");
    fs::write(&lock, "Pricing Shop 1.0").unwrap();
    verify(10, Some((&lock, 2)), "Int");
    let module = high.join("Pricing.pm");
    fs::write(&lock, "Pricing Shop 1.0 1 2").unwrap();
    verify(11, Some((&lock, 2)), "Unchecked");
    fs::write(&module, "package Pricing v1.2.3;").unwrap();
    verify(12, Some((&module, 1)), "Int");
    fs::write(&module, "package Pricing; our $VERSION=2;").unwrap();
    verify(13, Some((&module, 2)), "Unchecked");
    fs::write(&module, "package Pricing; our $VERSION='1.23';").unwrap();
    verify(14, Some((&module, 2)), "Int");
    fs::write(&lock, "Pricing Shop 1.0 v1.2.0 v1.3.0").unwrap();
    verify(141, Some((&lock, 2)), "Unchecked");
    for (id, rhs, expected) in [
        (142, "version->declare('1.2')", "Int"),
        (143, "version->parse('1.2')", "Unchecked"),
        (144, "version->parse('1.002')", "Int"),
        (145, "version->declare(compute())", "Unchecked"),
        (146, "version->declare(q{1.2})", "Int"),
        (147, "version::qv(q[1.2])", "Int"),
        (148, "version::parse('1.002')", "Unchecked"),
        (149, "version->qv(q{1.2})", "Int"),
        (150, "qv('1.2')", "Int"),
        (151, "declare('1.2')", "Unchecked"),
        (152, "qv('1.2')", "Int"),
    ] {
        fs::write(
            &module,
            format!("package Pricing; use version; our $VERSION={rhs};"),
        )
        .unwrap();
        verify(id, Some((&module, 2)), expected);
    }
    fs::remove_file(&module).unwrap();
    verify(15, Some((&module, 3)), "Unchecked");
    let target = pinned.join("Pricing.pt");
    fs::write(
        &lock,
        "Pricing Shop 1.0 sha256=0aeae925de4a6dbdddf0b7927f8bfc27d8937566af1e2475f252309da9b75f7f",
    )
    .unwrap();
    verify(16, Some((&lock, 2)), "Int");
    fs::write(&target, "package Pricing; sub unit(): Str;").unwrap();
    verify(17, Some((&target, 2)), "Unchecked");
    fs::write(&target, "package Pricing; sub unit(): Int;").unwrap();
    verify(18, Some((&target, 2)), "Int");
    fs::remove_file(&lock).unwrap();
    verify(19, Some((&lock, 3)), "Str");
    assert!(registered);
    send(json!({"method":"shutdown","id":20,"params":null}));
    send(json!({"method":"exit","params":null}));
    assert!(child.wait().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn context_changes_in_open_interfaces_recompute_both_projections() {
    let dir = std::env::temp_dir().join(format!("kataron-context-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let api = Url::from_file_path(dir.join("Stock.pt"))
        .unwrap()
        .to_string();
    let app = Url::from_file_path(dir.join("order.pl"))
        .unwrap()
        .to_string();
    let original = "package Stock; sub lookup(): Context<Int, Tuple<Str, Int>>;";
    fs::write(dir.join("Stock.pt"), original).unwrap();
    let client =
        "my $units=Stock::lookup();\nmy ($sku,$price)=Stock::lookup();\nmy $required:Int=$price;";
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":Url::from_directory_path(&dir).unwrap().to_string()}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"languageId":"perl","text":client}}}),
    ];
    for version in 0..3 {
        if version == 1 {
            msgs.push(json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":api,"version":1,"languageId":"perl","text":"package Stock; sub lookup(): Context<Str, Tuple<Str, Str>>;"}}}));
        } else if version == 2 {
            msgs.push(
                json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":api}}}),
            );
        }
        for (line, column) in [(0, 5), (1, 11)] {
            msgs.push(json!({"id":10+version*2+line,"method":"textDocument/hover","params":{"textDocument":{"uri":app},"position":{"line":line,"character":column}}}));
        }
    }
    msgs.push(json!({"id":100,"method":"shutdown","params":null}));
    msgs.push(json!({"method":"exit","params":null}));
    for m in &mut msgs {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&msgs);
    fs::remove_dir_all(dir).unwrap();
    for (id, want) in [
        (10, "$units: Int"),
        (11, "$price: Int"),
        (12, "$units: Str"),
        (13, "$price: Str"),
        (14, "$units: Int"),
        (15, "$price: Int"),
    ] {
        let reply = replies.iter().find(|r| r["id"] == id).unwrap();
        assert!(
            reply["result"]["contents"]["value"]
                .as_str()
                .is_some_and(|s| s.contains(want)),
            "{reply}"
        );
    }
    let issues: Vec<_> = replies
        .iter()
        .filter(|m| m["params"]["uri"] == app)
        .map(|m| &m["params"]["diagnostics"])
        .collect();
    assert_eq!(issues.len(), 3);
    assert_eq!(issues[0], &json!([]));
    assert_eq!(issues[1][0]["code"], "TypeMismatch");
    assert_eq!(issues[1][0]["range"]["start"]["line"], 2);
    assert_eq!(issues[2], issues[0]);
}

#[test]
fn generated_reader_loses_its_type_when_the_validator_import_changes() {
    let dir = std::env::temp_dir().join(format!("kataron-reader-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("kataron.rules.json"),
        include_bytes!("../example/extension/kataron.rules.json"),
    )
    .unwrap();
    let uri = |file: &str| Url::from_file_path(dir.join(file)).unwrap().to_string();
    let model = uri("Inventory.pm");
    let app = uri("app.pl");
    let original = "package Inventory; use Moo; use Types::Standard qw(Int);\nhas units=>(is=>'ro',isa=>Int,required=>1);";
    let src = "my $item=Inventory->new(units=>3);\nmy $units=$item->units;\nmy $error:Int='wrong';";
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":Url::from_directory_path(&dir).unwrap().to_string()}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":model,"version":1,"languageId":"perl","text":original}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"languageId":"perl","text":src}}}),
    ];
    for version in 1..=3 {
        if version > 1 {
            let code = if version == 2 {
                original.replace("Types::Standard", "Other")
            } else {
                original.into()
            };
            msgs.push(json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":model,"version":version},"contentChanges":[{"text":code}]}}));
        }
        for (method, column) in [("hover", 6), ("definition", 18)] {
            msgs.push(json!({"id":version*10+column,"method":format!("textDocument/{method}"),"params":{"textDocument":{"uri":app},"position":{"line":1,"character":column}}}));
        }
    }
    msgs.push(json!({"id":100,"method":"shutdown","params":null}));
    msgs.push(json!({"method":"exit","params":null}));
    for m in &mut msgs {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&msgs);
    fs::remove_dir_all(dir).unwrap();
    let answer = |id: i32| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert!(
        answer(16).to_string().contains("$units: Int"),
        "{replies:?}"
    );
    assert!(answer(26).to_string().contains("$units: Unchecked"));
    assert_eq!(answer(16), answer(36));
    assert_eq!(answer(38), &Value::Null);
    assert_eq!(answer(28)["uri"], model);
    assert_eq!(answer(28), answer(48));
    let diagnostics: Vec<_> = replies
        .iter()
        .filter(|m| m["params"]["uri"] == app)
        .map(|m| &m["params"]["diagnostics"])
        .collect();
    assert_eq!(diagnostics.len(), 3);
    assert_eq!(diagnostics[0][0]["code"], "TypeMismatch");
    assert!(
        diagnostics[1]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "TypeMismatch")
    );
    assert_eq!(diagnostics[0], diagnostics[2]);
}

#[test]
fn edited_pinned_interface_cannot_publish_unverified_exports() {
    let root = std::env::temp_dir().join(format!("kt-overlay-pin-{}", std::process::id()));
    let dir = root.join(".kataron/interfaces/Shop/1");
    fs::create_dir_all(&dir).unwrap();
    let source = "package Pricing; sub price(): Int;";
    let pinned = dir.join("Pricing.pt");
    fs::write(&pinned, source).unwrap();
    fs::write(
        root.join("kataron.interfaces.lock"),
        "Pricing Shop 1 sha256=67998e97f7003c1ff1f9d8b555214018ea382a9305c0971d2ed99ea97c39e777",
    )
    .unwrap();
    let app = Url::from_file_path(root.join("client.pl"))
        .unwrap()
        .to_string();
    let api = Url::from_file_path(pinned).unwrap().to_string();
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":Url::from_directory_path(&root).unwrap().to_string()}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"text":"use Pricing; my $price = Pricing::price();"}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":api,"version":1,"text":source}}}),
    ];
    for (version, result) in [(1, "Int"), (2, "Str"), (3, "Int")] {
        if version > 1 {
            msgs.push(json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":api,"version":version},"contentChanges":[{"text":source.replace("Int",result)}]}}));
        }
        msgs.push(json!({"id":version+10,"method":"textDocument/hover","params":{"textDocument":{"uri":app},"position":{"line":0,"character":18}}}));
    }
    msgs.push(json!({"method":"shutdown","id":20,"params":null}));
    msgs.push(json!({"method":"exit","params":null}));
    for m in &mut msgs {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&msgs);
    fs::remove_dir_all(root).unwrap();
    for (id, ty) in [(11, "Int"), (12, "Unchecked"), (13, "Int")] {
        let reply = replies.iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(
            reply["result"]["contents"]["value"],
            format!("$price: {ty}"),
            "{reply}"
        );
    }
}

#[test]
fn companion_keeps_type_features_and_yields_perl_editor_requests() {
    let dir = std::env::temp_dir().join(format!("kataron-companion-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let url = |name: &str| Url::from_file_path(dir.join(name)).unwrap().to_string();
    let uri = url("demo.pl");
    let pt = url("Price.pt");
    let doc = json!({"uri":uri});
    let mut msgs = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"initializationOptions":{"mode":"companion"}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":pt,"text":"package Price; sub total($x: Int): Int;","version":1,"languageId":"kataron"}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"text":"my $n = Price::total('bad');","version":1,"languageId":"perl"}}}),
        json!({"id":2,"method":"textDocument/formatting","params":{"textDocument":doc}}),
        json!({"id":3,"method":"textDocument/hover","params":{"textDocument":doc}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"my $n = Price::total(2);"}]}}),
        json!({"id":4,"method":"textDocument/inlayHint","params":{"textDocument":doc}}),
        json!({"id":5,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for m in &mut msgs {
        m["jsonrpc"] = json!("2.0");
    }
    let replies = serve(&msgs);
    fs::remove_dir_all(dir).unwrap();
    let response = |id: i32| replies.iter().find(|m| m["id"] == id).unwrap();
    let caps = &response(1)["result"]["capabilities"];
    for key in [
        "documentFormattingProvider",
        "completionProvider",
        "definitionProvider",
        "hoverProvider",
        "documentSymbolProvider",
        "referencesProvider",
        "renameProvider",
        "signatureHelpProvider",
    ] {
        assert!(caps.get(key).is_none(), "{key}");
    }
    assert_eq!(caps["inlayHintProvider"], true);
    assert_eq!(
        caps["codeActionProvider"]["codeActionKinds"],
        json!(["quickfix"])
    );
    assert!(caps["semanticTokensProvider"].is_object());
    for id in [2, 3] {
        assert_eq!(response(id)["error"]["code"], -32601)
    }
    let reports: Vec<_> = replies
        .iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri)
        .map(|m| &m["params"]["diagnostics"])
        .collect();
    assert_eq!(reports[0][0]["source"], "kataron");
    assert_eq!(reports[0][0]["code"], "TypeMismatch", "{reports:?}");
    assert_eq!(reports.last().unwrap(), &&json!([]));
    assert_eq!(response(4)["result"][0]["label"], ": Int");
}
