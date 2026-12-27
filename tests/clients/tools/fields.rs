use super::server::serve;
use serde_json::json;
use std::fs;
use url::Url;

#[test]
fn daily_json_hover_and_edits_use_the_same_shape() {
    let src = include_str!("../../fixtures/daily/config.pl");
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
    let src = include_str!("../../../example/checkout/receipt.pl");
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
fn field_operations_follow_identity_across_modules_and_unsaved_edits() {
    let root = fs::canonicalize("example/checkout").unwrap();
    let uri = Url::from_file_path(root.join("receipt.pl"))
        .unwrap()
        .to_string();
    let src = include_str!("../../../example/checkout/receipt.pl");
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
