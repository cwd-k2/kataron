use kataron::{Workspace, rules::Rules};
use serde_json::json;
use std::{fs, path::Path, process::Command};

fn rules(data: &str) -> Rules {
    Rules::parse([data.as_bytes()]).unwrap()
}
fn project() -> Rules {
    rules(include_str!("../../example/extension/kataron.rules.json"))
}
fn codes(w: &Workspace) -> Vec<&'static str> {
    w.analyze()
        .values()
        .flat_map(|r| r.issues().iter().map(|d| d.code))
        .collect()
}

#[test]
fn no_implicit_framework_and_third_party_field_syntax() {
    let mut w = Workspace::default();
    w.insert(
        "Model.pm",
        "package Model; use My::Record; column count => (mode=>'open', kind=>'whole', needed=>1);"
            .into(),
    );
    w.insert(
        "x.pl",
        "my $m=Model->build(count=>1); my $n: Int=$m->count; $m->count(2);".into(),
    );
    assert!(codes(&w).contains(&"Unchecked"));
    let mut snapshot = w.snapshot();
    let data = json!({"version":2,"rules":[
        {"name":"syntax","head":["entry","?p","?key"],"body":[
            ["use","My::Record"],["declaration","?p","column"],["arg","0",["str","?key"]],
            ["pairs","1",[["kind",["str","whole"]],["mode",["str","open"]],["needed",["number","1"]]]]]},
        {"name":"binding","head":["define","?key",[["named","?p"],"Int"],"Int","1","0"],"body":[["entry","?p","?key"]]},
        {"name":"parameter","head":["parameter","build","?key","Int","required",["named","?p"],"0"],"body":[["entry","?p","?key"]]}
    ]});
    w.set_rules(rules(&data.to_string()));
    assert!(!snapshot.update(&w, "Model.pm"));
    assert!(codes(&w).is_empty(), "{:?}", w.analyze());
    w.insert(
        "x.pl",
        "my $m=Model->build(); $m->count('bad'); Model->new(count=>1);".into(),
    );
    assert_eq!(codes(&w), ["MissingField", "TypeMismatch", "Unchecked"]);
    w.set_rules(Rules::default());
    w.insert(
        "Model.pm",
        "package Model; use Moo; has count => (is=>'rw', isa=>moo_isa('Int'));".into(),
    );
    assert!(codes(&w).contains(&"Unchecked"));
}
#[test]
fn alias_literal_dispatch_parametric_calls_and_effects() {
    let mut w = Workspace::default();
    w.set_rules(project());
    w.insert(
        "a.pl",
        r#"use Local::Settings qw(Count setting first);
        sub f[Pure](): Count { setting('port') }
        my $host: Str = setting('host');
        my $port: Count = Local::Settings::setting('port');
        my $a: Int | Undef=first([1,2]);
        my $b: Str | Undef=first(['hello']);
        my $bad: Str=setting('port');
        my $wrong: Str | Undef=first([1,2]);
        setting($dynamic);
        setting('other');"#
            .into(),
    );
    assert_eq!(
        codes(&w),
        ["TypeMismatch", "TypeMismatch", "Unchecked", "Unchecked"],
        "{:?}",
        w.analyze()
    );
}
#[test]
fn explicit_contracts_win_and_conflicting_models_fail() {
    let mut w = Workspace::default();
    w.set_rules(project());
    w.insert(
        "a.pl",
        "package Local::Settings; sub setting($key: Str): Str {'x'} my $x: Int=setting('port');"
            .into(),
    );
    assert_eq!(codes(&w), ["TypeMismatch"]);
    let src = include_bytes!("../../example/extension/kataron.rules.json").as_slice();
    assert!(Rules::parse([src, src]).is_ok());
    let other=br#"{"version":2,"rules":[{"name":"conflict","head":["alias","Local::Settings","Count","Str"],"body":[]}]}"#;
    assert!(Rules::parse([src, other]).is_err());
    for invalid in [
        r#"{"version":42,"rules":[]}"#,
        r#"{"version":2,"rules":[{"kind":"run","script":"die"}]}"#,
        r#"{"version":2,"rules":[{"name":"bad","head":["result"],"body":[]}]}"#,
        r#"{"version":2,"rules":[{"name":"bad","head":["x"],"body":[],"extra":"oops"}]}"#,
        r#"{"version":2,"rules":[{"name":"bad","head":["alias","A","Int","Str"],"body":[]}]}"#,
    ] {
        assert!(Rules::parse([invalid.as_bytes()]).is_err(), "{invalid}");
    }
}

#[test]
fn generated_and_checked_in_manifests_agree() {
    let dir = std::env::temp_dir().join(format!("kataron-model-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("manual.json");
    let p = Command::new("perl")
        .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/perl/blib/arch"))
        .args(["tools/bin/kataron-dev", "rules", "--output"])
        .arg(&manifest)
        .output()
        .unwrap();
    assert!(p.status.success(), "{p:?}");
    assert_eq!(
        fs::read(&manifest).unwrap(),
        include_bytes!("../../example/extension/kataron.rules.json")
    );
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("perl/lib");
    let cli = env!("CARGO_BIN_EXE_kataron");
    let script = dir.join("app.pl");
    let provider = dir.join("rules.pl");
    fs::write(
        &provider,
        r#"use v5.40;
use Kataron::Rules qw(add_rule write_rules);
BEGIN {
    my %schema = (port => 'Int');
    for my $key (keys %schema) {
        add_rule "setting/$key", [signature => 'Local::Settings', "[Pure](Str) -> $schema{$key}"],
            [call => 'Local::Settings::setting'], [literal => 0, $key];
    }
}
write_rules("generated.json");
"#,
    )
    .unwrap();
    let build = Command::new("perl")
        .current_dir(&dir)
        .arg("-I")
        .arg(&lib)
        .arg(&provider)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    for (actual, ok) in [("Int", true), ("Str", false)] {
        fs::write(
            &script,
            format!("use v5.40; use Kataron; my $n: {actual} = Local::Settings::setting('port');"),
        )
        .unwrap();
        let live = Command::new(cli)
            .arg("check")
            .current_dir(&dir)
            .args(["--rules", "generated.json"])
            .arg(&script)
            .output()
            .unwrap();
        assert_eq!(live.status.success(), ok, "{live:?}");
        let saved = Command::new(cli)
            .arg("check")
            .current_dir(&dir)
            .arg("--rules")
            .arg(&manifest)
            .arg(&script)
            .output()
            .unwrap();
        assert_eq!(saved.status.success(), ok, "{saved:?}");
        assert_eq!(live.stdout, saved.stdout);
        if !ok {
            assert!(String::from_utf8_lossy(&live.stdout).contains("TypeMismatch"))
        }
        assert!(!dir.join("kataron.rules.json").exists());
    }
    fs::write(dir.join("kataron.rules.json"), "{}").unwrap();
    let status = Command::new(cli)
        .arg("check")
        .current_dir(&dir)
        .arg(&script)
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(2));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn user_adapter_checks_consumers_from_a_generated_manifest() {
    let dir = std::env::temp_dir().join(format!("kataron-provider-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("Schema.pm"),
        r#"
package Schema;
use v5.40;
use Kataron::Rules qw(add_rule);
UNITCHECK {
    add_rule 'column type', [column_type => 'whole', 'Int'], [use => 'Schema'];
    add_rule 'add argument', [parameter => 'build','?key','?t','required',[named => '?p'],0],
        [declaration => '?p','column'], [arg => 0, [str => '?key']],
        [pairs => 1, [[kind => [str => '?raw']], [mode => [str => 'open']], [needed => [number => 1]]]],
        [column_type => '?raw','?t'];
}
1;
"#,
    )
    .unwrap();
    fs::write(
        dir.join("Model.pm"),
        r#"package Model;
use v5.40;
use Schema;
sub column (@args) {}
column count => (mode=>'open', kind=>'whole', needed=>1);
1;
"#,
    )
    .unwrap();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("perl/lib");
    for (arg, ok) in [("count=>2", true), ("count=>'bad'", false)] {
        fs::write(
            dir.join("main.pl"),
            format!("use v5.40; use Kataron; use Model; my $m = Model->build({arg});"),
        )
        .unwrap();
        let build = Command::new("perl")
            .current_dir(&dir)
            .arg("-I")
            .arg(&lib)
            .args(["-I.", "-MSchema", "-e", "Kataron::Rules::write_rules()"])
            .output()
            .unwrap();
        assert!(build.status.success(), "{build:?}");
        let status = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("check")
            .current_dir(&dir)
            .args(["Model.pm", "main.pl"])
            .output()
            .unwrap();
        assert_eq!(status.status.success(), ok, "{status:?}");
        if !ok {
            assert!(
                String::from_utf8_lossy(&status.stdout).contains("TypeMismatch"),
                "{status:?}"
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn typed_selection_distinguishes_a_rule_miss_from_an_open_call() {
    let mut w = Workspace::default();
    let data = json!({"version":2,"rules":[
        {"name":"claim","head":["recognize"],"body":[["call","HTTP::Date::time2str"]]},
        {"name":"project","head":["result","Int"],"body":[
            ["call","HTTP::Date::time2str"],["type","0","Int"]]}
    ]});
    w.set_rules(rules(&data.to_string()));
    w.insert(
        "client",
        r#"
my $n: Int = HTTP::Date::time2str(4);
HTTP::Date::time2str('wrong');
my $path: Str | Undef = Cwd::getcwd();
"#
        .into(),
    );
    let reports = w.analyze();
    let issues = &reports["client"].issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "Unchecked");
    assert!(issues[0].message.contains("no rule matches"), "{issues:?}");
}

#[test]
fn declaration_prototypes_belong_to_explicit_imports() {
    let ruleset = json!({"version":2,"rules":[
        {"name":"unary","head":["unary_import","Domain","Vector"],"body":[]},
        {"name":"getter","head":["define","?key",[["named","?p"]],["array","Int"],"1","0"],"body":[["declared","?p","?key"]]},
        {"name":"ctor","head":["parameter","build","?key",["array","Int"],"required",["named","?p"],"0"],"body":[["declared","?p","?key"]]},
        {"name":"column","head":["declared","?p","?key"],"body":[
            ["declaration","?p","column"],["arg","0",["str","?key"]],
            ["imported","Domain","Vector"],["imported","Domain","Whole"],
            ["pairs","1",[["shape",["apply","Vector",["array_literal",["bareword","Whole"]]]],["visible",["number","1"]]]]]}
    ]});
    let mut w = Workspace::default();
    w.set_rules(rules(&ruleset.to_string()));
    w.insert(
        "Batch.pm",
        "package Batch; use Domain qw(Vector Whole);column ids=>(shape=>Vector[Whole],visible=>1);"
            .into(),
    );
    w.insert(
        "app.pl",
        "my $b=Batch->build(ids=>[1]); my $ids=$b->ids; my $bad:Str=$ids;".into(),
    );
    let reports = w.analyze();
    assert!(reports["Batch.pm"].issues().is_empty(), "{reports:?}");
    assert_eq!(codes(&w), ["TypeMismatch"]);
    assert!(
        reports["app.pl"]
            .symbols()
            .iter()
            .any(|v| v.name == "$ids" && v.notation() == "ArrayRef<Int>"),
        "{reports:?}"
    );
    for head in [
        json!(["imported", "F", "T"]),
        json!(["unary_import", "A", "bad name"]),
        json!(["unary_import", "A"]),
    ] {
        let invalid = json!({"version":2,"rules":[{"name":"fake","head":head,"body":[]}]});
        assert!(Rules::parse([invalid.to_string().as_bytes()]).is_err());
    }
}

#[test]
fn class_result_fills_only_the_unresolved_literal_method_call() {
    let mut w = Workspace::default();
    w.insert(
        "Cache.pm",
        r#"package Cache;
my $held = external();
sub fetch($class) { $held }
sub fixed { 42 }
sub typed($class): Int { 1 }
"#
        .into(),
    );
    w.insert(
        "main.pl",
        r#"
my $literal = Cache->fetch();
my $function = Cache::fetch('Cache');
my $key = 'Cache'; my $dynamic = $key->fetch();
my $fixed = Cache->fixed();
my $typed = Cache->typed();
my $extra = Cache->fetch(1);
"#
        .into(),
    );
    let mut snapshot = w.snapshot();
    let mut clauses: Vec<_> = ["fetch", "fixed", "typed"]
        .into_iter()
        .map(|name| {
            json!({
                "name":name, "head":["result","Str"], "body":[["class_call","Cache",name,"0"]]
            })
        })
        .collect();
    let manifest =
        |rows: &[serde_json::Value]| rules(&json!({"version":2,"rules":rows}).to_string());
    w.set_rules(manifest(&clauses));
    snapshot.update(&w, "Cache.pm");
    assert_eq!(snapshot.reports(), &w.analyze());
    let client = &snapshot.reports()["main.pl"];
    let ty = |name: &str| {
        client
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap()
            .notation()
    };
    assert_eq!(ty("$literal"), "Str");
    for name in ["$function", "$dynamic", "$extra"] {
        assert_eq!(ty(name), "Unchecked", "{name}");
    }
    for name in ["$fixed", "$typed"] {
        assert_eq!(ty(name), "Int");
    }
    assert!(client.issues().iter().any(|d| d.code == "ArityMismatch"));
    clauses.push(
        json!({"name":"other","head":["result","Int"],"body":[["class_call","Cache","fetch","0"]]}),
    );
    w.set_rules(manifest(&clauses));
    assert!(codes(&w).contains(&"InvalidDerivation"));
    w.set_rules(Rules::default());
    snapshot.update(&w, "Cache.pm");
    assert_eq!(snapshot.reports(), &w.analyze());
    assert!(
        snapshot.reports()["main.pl"]
            .symbols()
            .iter()
            .any(|s| s.name == "$literal" && s.notation() == "Unchecked")
    );
    let forged = json!({"version":2,"rules":[{"name":"spoof","head":["class_call","Cache","fetch","0"],"body":[]} ]});
    assert!(Rules::parse([forged.to_string().as_bytes()]).is_err());
}

#[test]
fn project_helpers_require_exact_package_import_and_option_evidence() {
    let generator = Command::new("perl")
        .args([
            "-Iperl/lib",
            "-e",
            r#"
use Kataron::Provider::Objects ();
use Kataron::Rules qw(add_rule rules_json);
UNITCHECK {
    Kataron::Provider::Objects::attribute_helper('Cart', 'My::DSL', 'option', 'rw', 'label');
    Kataron::Provider::Objects::attribute_helper('Cart', 'My::DSL', 'readonly', 'ro');
    add_rule 'ints', [object_constraint => 'My::DSL', [str => 'Ints'], [array => 'Int']],
        [object_candidate => 'My::DSL', [str => 'Ints']];
}
print rules_json();
"#,
        ])
        .output()
        .unwrap();
    assert!(generator.status.success(), "{generator:?}");
    let mut w = Workspace::default();
    w.set_rules(Rules::parse([generator.stdout.as_slice()]).unwrap());
    let source = r#"package Cart;
use My::DSL;
option ids => (label => 'id', isa => 'Ints');
readonly fixed => (isa => 'Ints');
sub save {
 my ($self)=@_;
 $self->ids([map { $_ } 1,2]);
 $self->ids([map { [] } 1,2]);
 $self->fixed([1]);
}
"#;
    w.insert("Cart.pm", source.into());
    let original = w.analyze();
    let issues = original["Cart.pm"].issues();
    assert_eq!(
        issues.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch", "ArityMismatch"],
        "{issues:?}"
    );
    assert_eq!(&source[issues[0].span.clone()], "[]");
    for changed in [
        source.replace("package Cart", "package Other"),
        source.replace("use My::DSL;", ""),
        source.replace("label => 'id'", "label => $variable"),
        source.replace("label => 'id'", "label => 'id', label => 'duplicate'"),
        source.replace("label => 'id'", "label => 'id', coerce => 1"),
        source.replace("label => 'id'", "title => 'id'"),
    ] {
        w.insert("Cart.pm", changed);
        let cs = codes(&w);
        assert!(
            cs.contains(&"Unchecked") && !cs.contains(&"TypeMismatch"),
            "{cs:?}"
        );
    }
}

#[test]
fn framework_providers_select_rules_without_loading_runtime_packages() {
    let generate = |modules: &[&str]| {
        let mut source = String::from(
            r#"
            BEGIN {
                unshift @INC, sub {
                    die "loaded runtime module $_[1]" if $_[1] =~ m{^(?:Moo|Mouse|Type/Tiny|Kataron/Adapter)(?:/|\.pm)};
                    return;
                };
            }
            use Kataron::Rules qw(rules_json);
        "#,
        );
        for name in modules {
            source.push_str(&format!("use Kataron::Provider::{name} ();\n"));
        }
        source.push_str("print rules_json();");
        let out = Command::new("perl")
            .args(["-Iperl/lib", "-e", &source])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Rules::parse([out.stdout.as_slice()]).unwrap();
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let names = |modules: &[&str]| {
        generate(modules)["rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let moo = names(&["Moo"]);
    let mouse = names(&["Mouse"]);
    assert!(moo.contains(&"object/framework/Moo".into()));
    assert!(!moo.contains(&"object/framework/Mouse".into()));
    assert!(!moo.contains(&"object/mouse/Int".into()));
    assert!(mouse.contains(&"object/mouse/Int".into()));
    assert!(!mouse.contains(&"object/framework/Moo".into()));
    assert_eq!(
        generate(&["Objects", "TypeTiny"]),
        generate(&["Moo", "Mouse", "TypeTiny"])
    );
}

#[test]
fn native_perl_operators_are_local_to_their_manifest() {
    let run = Command::new("perl")
        .args([
            "-Iperl/lib",
            "-Itests/fixtures/typeops",
            "tests/fixtures/typeops/provider.pl",
        ])
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let mut ws = Workspace::default();
    ws.insert(
        "client.pl",
        include_str!("../fixtures/typeops/client.pl").into(),
    );
    let baseline = ws.analyze();
    assert!(!baseline["client.pl"].issues().is_empty());
    ws.set_rules(Rules::parse([run.stdout.as_slice()]).unwrap());
    let report = ws.analyze().remove("client.pl").unwrap();
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for (name, expected) in [
        ("$id", "Int | Undef"),
        ("$tag", "Str | Undef"),
        ("$first", "Int | Undef"),
        ("$last", "Str | Undef"),
        ("$missing", "Undef"),
    ] {
        let symbol = report
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(symbol.notation(), expected);
    }
    let mut snapshot = ws.snapshot();
    let mut misses = Workspace::default();
    misses.set_rules(Rules::parse([run.stdout.as_slice()]).unwrap());
    for expr in [
        "Local::at([1], '1')",
        "Local::at([1], 01)",
        "Local::at([1], 0, 2)",
        "Local::lookup(+{id=>1}, 'id', 3)",
        "Local::lookup(+{id=>1}, 0)",
    ] {
        misses.insert("miss.pl", format!("my $x = {expr};"));
        assert!(codes(&misses).contains(&"Unchecked"), "{expr}");
    }
    let mut changed: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    let op = changed["rules"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["head"][1] == "Local::Rules::lookup")
        .unwrap();
    op["body"][1][2] = json!("defined");
    ws.set_rules(rules(&changed.to_string()));
    snapshot.update(&ws, "client.pl");
    assert_eq!(snapshot.reports(), &ws.analyze());
    assert_eq!(
        snapshot.reports()["client.pl"]
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "$tag")
            .unwrap()
            .notation(),
        "Str"
    );
    ws.set_rules(Rules::default());
    assert_eq!(ws.analyze(), baseline);
}

#[test]
fn malformed_operators_are_rejected_before_analyzing_clients() {
    for body in [
        json!([["let", "r", "take", "x", "x"], ["return", "r"]]),
        json!([["let", "r", "Local::bad", "x"], ["return", "r"]]),
        json!([["let", "r", "store", "x"], ["return", "r"]]),
        json!([["let", "r", "reverse", "y"], ["return", "r"]]),
        json!([["let", "x", "reverse", "x"], ["return", "x"]]),
        json!([["let", "y", "reverse", "x"]]),
        json!([["const", "r", "Index", "abc"], ["return", "r"]]),
    ] {
        let manifest = json!({"version":2,"rules":[{"name":"bad","head":["operator","Local::bad","x:Seq"],"body":body}]});
        assert!(
            Rules::parse([manifest.to_string().as_bytes()]).is_err(),
            "{manifest}"
        );
    }
}

#[test]
fn result_operators_are_linked_even_without_a_call_site() {
    let forged = json!({"version":2,"rules":[
        {"name":"forged index","head":["integer","1","0"],"body":[]}
    ]});
    assert!(Rules::parse([forged.to_string().as_bytes()]).is_err());
    for (name, source, expected) in [
        ("Kataron::Operations::final_item", "type", true),
        ("Kataron::Operations::final_item", "literal", false),
        ("Kataron::Operations::final_item", "integer", false),
        ("Kataron::Operations::range", "type", false),
        ("Local::absent", "type", false),
        ("Local::size", "type", false),
    ] {
        let manifest = json!({"version":2,"rules":[
            {"name":"size","head":["operator","Local::size","x:Seq"],
             "body":[["let","n","length","x"],["return","n"]]},
            {"name":"result","head":["result",["apply",name,"?x"]],
             "body":[["call","Local::f"],[source,"0","?x"]]}
        ]});
        assert_eq!(
            Rules::parse([manifest.to_string().as_bytes()]).is_ok(),
            expected,
            "{manifest}"
        );
    }
}

#[test]
fn package_dsl_context_follows_imports_and_preserves_explicit_signatures() {
    let mut ws = Workspace::default();
    ws.insert(
        "Types.pm",
        include_str!("../fixtures/typeops/Local/Types.pm").into(),
    );
    ws.insert(
        "Rules.pm",
        include_str!("../fixtures/typeops/Local/Rules.pm").into(),
    );
    for with_sources in [false, true] {
        if with_sources {
            ws.insert(
                "TypeLibrary.pt",
                include_str!("../../ext/stdlib/Kataron/TypeLibrary.pt").into(),
            );
            ws.insert(
                "For.pt",
                include_str!("../../ext/stdlib/Kataron/Rules/For.pt").into(),
            );
        }
        let reports = ws.analyze();
        for report in reports.values() {
            assert!(report.issues().is_empty(), "{:?}", report.issues());
        }
        assert!(reports["Rules.pm"].symbols().iter().any(|s|
            s.name == "$row" && s.notation() == "Object<Kataron::Rules::Types::Value>"));
    }
    for setup in [
        "",
        "use Kataron::TypeLibrary ();",
        "use Kataron::TypeLibrary; package Other;",
    ] {
        let mut ws = Workspace::default();
        ws.insert(
            "Other.pm",
            format!(
                "package Local; {setup} operator 'item', [Seq], sub ($x) {{ $x }}; my $v=item(1);"
            ),
        );
        assert!(codes(&ws).contains(&"Unchecked"), "{setup}");
    }
    let mut ws = Workspace::default();
    ws.insert("Other.pm", "package Local; use Kataron::Rules::For 'App::Model'; result 'f', [Type], sub ($v: Int): Int { $v };".into());
    let reports = ws.analyze();
    assert!(
        reports["Other.pm"]
            .symbols()
            .iter()
            .any(|s| s.name == "$v" && s.notation() == "Int")
    );
}
