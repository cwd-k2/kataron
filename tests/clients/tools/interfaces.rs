use super::server::Session;
use super::server::{serve, serve_with};
use serde_json::{Value, json};
use std::{fs, process::Command};
use url::Url;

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
    let mut server = Session::start(
        Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("lsp")
            .env("PERL5LIB", std::env::join_paths([&high, &low]).unwrap()),
    );
    let url = |p: &std::path::Path| Url::from_file_path(p).unwrap().to_string();
    server.send(
        json!({"id":1,"method":"initialize","params":{"rootUri":url(&root),"capabilities":{"workspace":{"didChangeWatchedFiles":{"dynamicRegistration":true,"relativePatternSupport":true}}}}}),
    );
    assert_eq!(server.receive()["id"], 1);
    server.send(json!({"method":"initialized","params":{}}));
    server.send(
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":url(&app),"version":1,"text":src}}}),
    );
    let mut registered = false;
    let mut verify = |id: i32, change: Option<(&std::path::Path, i32)>, ty: &str| {
        if let Some((path, event)) = change {
            server.send(
                json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":url(path),"type":event}]}}),
            );
        }
        server.send(
            json!({"method":"textDocument/hover","id":id,"params":{"textDocument":{"uri":url(&app)},"position":{"line":1,"character":5}}}),
        );
        let mut diagnostics = None;
        loop {
            let msg = server.receive();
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
                server.send(json!({"id":msg["id"],"result":null}));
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
    server.send(json!({"method":"shutdown","id":20,"params":null}));
    server.send(json!({"method":"exit","params":null}));
    server.finish();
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
        include_bytes!("../../../example/extension/kataron.rules.json"),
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
