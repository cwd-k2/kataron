use super::server::serve;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use url::Url;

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
