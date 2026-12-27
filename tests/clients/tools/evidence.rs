use super::server::Session;
use super::server::serve;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use url::Url;

#[test]
fn unsaved_library_and_accessor_are_shared_by_the_server() {
    let temp = std::env::temp_dir().join(format!("kataron-adapter-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    fs::write(
        temp.join("kataron.rules.json"),
        include_bytes!("../../../tests/fixtures/rules/example.json"),
    )
    .unwrap();
    let root = Url::from_directory_path(&temp).unwrap().to_string();
    let url = |file: &str| Url::from_file_path(temp.join(file)).unwrap().to_string();
    let lib = url("NetworkTypes.pm");
    let class = url("Endpoint.pm");
    let app = url("app.pl");
    let types = include_str!("../../../example/extension/NetworkTypes.pm");
    let src = "use NetworkTypes qw(Port); my $e=Endpoint->new(port=>80);\nmy $n: Int=$e->port;";
    let open = |uri: &str, text: &str| json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"perl","version":1,"text":text}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"capabilities":{},"rootUri":root}}),
        json!({"method":"initialized","params":{}}),
        open(&lib, types),
        open(
            &class,
            include_str!("../../../example/extension/Endpoint.pm"),
        ),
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
    let mut server = Session::start(
        Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("lsp")
            .current_dir(&dir),
    );
    server.send(json!({"id":1,"method":"initialize","params":{"rootUri":root,"capabilities":{}}}));
    assert_eq!(server.receive()["id"], 1);
    server.send(json!({"method":"initialized","params":{}}));
    assert_eq!(server.receive()["params"]["uri"], model);
    let text = "my $p: Int = Local::Settings::setting('port'); Local::Settings::setting('host');";
    server.send(
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":app,"version":1,"languageId":"perl","text":text}}}),
    );
    assert_eq!(
        server.receive()["params"]["diagnostics"][0]["code"],
        "Unchecked"
    );
    for (event, data, code) in [
        (
            1,
            Some(include_str!("../../../tests/fixtures/rules/example.json")),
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
        server.send(
            json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":model,"type":event}]}}),
        );
        let status = server.receive();
        assert_eq!(status["params"]["uri"], model);
        if data == Some("bad") {
            assert_eq!(status["params"]["diagnostics"][0]["code"], "InvalidRules")
        } else {
            assert_eq!(status["params"]["diagnostics"], json!([]))
        }
        let diagnostics = server.receive();
        assert_eq!(diagnostics["params"]["uri"], app);
        assert_eq!(diagnostics["params"]["version"], 1);
        if code.is_empty() {
            assert_eq!(diagnostics["params"]["diagnostics"], json!([]));
            server.send(
                json!({"id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":app},"position":{"line":0,"character":29}}}),
            );
            assert!(
                server.receive()["result"]["contents"]["value"]
                    .as_str()
                    .unwrap()
                    .contains("(Str) -> Int")
            );
            server.send(
                json!({"id":4,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":app},"position":{"line":0,"character":44}}}),
            );
            assert!(
                server.receive()["result"]["signatures"][0]["label"]
                    .as_str()
                    .unwrap()
                    .contains("(Str) -> Int")
            );
        } else {
            assert_eq!(diagnostics["params"]["diagnostics"][0]["code"], code)
        }
    }
    server.send(json!({"id":3,"method":"shutdown","params":null}));
    assert_eq!(server.receive()["id"], 3);
    server.send(json!({"method":"exit","params":null}));
    server.finish();
    assert!(!dir.join("executed").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn recursive_rules_update_hover_and_diagnostics_on_unsaved_edits() {
    let temp = std::env::temp_dir().join(format!("kataron-recursive-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    fs::write(
        temp.join("kataron.rules.json"),
        include_bytes!("../../../tests/fixtures/rules/example.json"),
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
        include_str!("../../fixtures/packages/result.pl"),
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
        include_bytes!("../../../tests/fixtures/rules/example.json"),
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
fn editor_rechecks_proofs_and_import_flags_without_executing_the_file() {
    let uri = Url::from_file_path(std::env::temp_dir().join("kataron-logic.pl"))
        .unwrap()
        .to_string();
    let source = include_str!("../../../example/proofs/logic.pl");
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
fn static_rule_source_overrides_cache_and_follows_unsaved_edits() {
    let dir = std::env::temp_dir().join(format!("kataron-pt-rules-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let model = dir.join("kataron.rules.pt");
    let src = "package Project; def item: Rule = rule(['result','Int'], ['call','Shop::get']);";
    fs::write(&model, src).unwrap();
    fs::write(dir.join("kataron.rules.json"), "invalid stale cache").unwrap();
    let root = Url::from_directory_path(&dir).unwrap().to_string();
    let app = Url::from_file_path(dir.join("app.pl")).unwrap().to_string();
    let rule = Url::from_file_path(&model).unwrap().to_string();
    let open = |uri: &str, text: &str| json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"languageId":"perl","text":text}}});
    let mut messages = vec![
        json!({"id":1,"method":"initialize","params":{"rootUri":root,"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        open(&rule, src),
        open(&app, "my $value: Int = Shop::get();"),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":rule,"version":2},"contentChanges":[{"text":src.replace("'Int'","'Str'")} ]}}),
        json!({"id":2,"method":"shutdown","params":null}),
        json!({"method":"exit","params":null}),
    ];
    for message in &mut messages {
        message["jsonrpc"] = json!("2.0")
    }
    let replies = serve(&messages);
    fs::remove_dir_all(dir).unwrap();
    let ds: Vec<_> = replies
        .iter()
        .filter(|r| r["params"]["uri"] == app)
        .map(|r| &r["params"]["diagnostics"])
        .collect();
    assert_eq!(ds[0], &json!([]), "{replies:?}");
    assert_eq!(ds.last().unwrap()[0]["code"], "TypeMismatch", "{replies:?}");
    assert!(
        !replies
            .iter()
            .any(|r| r["params"]["diagnostics"][0]["code"] == "InvalidRules")
    );
}
