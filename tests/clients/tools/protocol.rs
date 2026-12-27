use super::server::serve;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use url::Url;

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
