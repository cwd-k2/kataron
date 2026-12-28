use kataron::{Workspace, rules::Rules};
use serde_json::json;
use std::{fs, path::Path, process::Command};

fn rules(data: &str) -> Rules {
    Rules::parse([data.as_bytes()]).unwrap()
}
fn project() -> Rules {
    rules(include_str!("../../tests/fixtures/rules/example.json"))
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
    let src = include_bytes!("../../tests/fixtures/rules/example.json").as_slice();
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
fn static_provider_and_distribution_cache_agree() {
    let dir = std::env::temp_dir().join(format!("kataron-model-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rules/example.json");
    let cli = env!("CARGO_BIN_EXE_kataron");
    let script = dir.join("app.pl");
    let provider = include_bytes!("../../example/extension/kataron.rules.pt");
    fs::write(dir.join("model.pt"), provider).unwrap();
    let theory = Rules::parse([provider.as_slice()]).unwrap();
    let proofs = theory.proofs().unwrap();
    project().verify(&proofs).unwrap();
    theory.verify(&project().proofs().unwrap()).unwrap();
    for (actual, ok) in [("Int", true), ("Str", false)] {
        fs::write(
            &script,
            format!("use v5.40; use Kataron; my $n: {actual} = Local::Settings::setting('port');"),
        )
        .unwrap();
        let live = Command::new(cli)
            .arg("check")
            .current_dir(&dir)
            .args(["--rules", "model.pt"])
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
fn user_adapter_checks_consumers_from_a_static_module() {
    let dir = std::env::temp_dir().join(format!("kataron-provider-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("Schema.pt"),
        r#"package Schema;
def column_type: Rule = rule(['column_type', 'whole', 'Int'], ['use', 'Schema']);
def parameter: Rule = rule(['parameter','build','?key','?t','required',['named','?p'],'0'],
    ['declaration','?p','column'],['arg','0',['str','?key']],
    ['pairs','1',[['kind',['str','?raw']],['mode',['str','open']],['needed',['number','1']]]],
    ['column_type','?raw','?t']);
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
    for (arg, ok) in [("count=>2", true), ("count=>'bad'", false)] {
        fs::write(
            dir.join("main.pl"),
            format!("use v5.40; use Kataron; use Model; my $m = Model->build({arg});"),
        )
        .unwrap();
        let status = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .arg("check")
            .current_dir(&dir)
            .args(["Schema.pt", "Model.pm", "main.pl"])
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
    let mut w = Workspace::default();
    w.set_rules(rules(r#"package Project;
use Kataron::Provider::Attributes ();
def option: Rule = rule(['recognize'], ['declaration','Cart','option'], ['use','My::DSL'], ['arg','0',['str','?name']]);
def readonly: Rule = rule(['recognize'], ['declaration','Cart','readonly'], ['use','My::DSL'], ['arg','0',['str','?name']]);
def rw: Rule = rule(['object_options','Cart','?name','My::DSL','?constraint','object/rw/optional','identity'],
    ['declaration','Cart','option'], ['use','My::DSL'], ['arg','0',['str','?name']],
    ['pairs','1',[['isa','?constraint'],['label',['str','?label']]]]);
def ro: Rule = rule(['object_options','Cart','?name','My::DSL','?constraint','object/ro/optional','identity'],
    ['declaration','Cart','readonly'], ['use','My::DSL'], ['arg','0',['str','?name']],
    ['pairs','1',[['isa','?constraint']]]);
def ints: Rule = rule(['object_constraint','My::DSL',['str','Ints'],['array','Int']],
    ['object_candidate','My::DSL',['str','Ints']]);
"#));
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
    for (framework, other) in [("Moo", "Mouse"), ("Mouse", "Moo")] {
        let source = format!(
            "package Test; use Kataron::Provider::{framework} (); def test: Goal = goal(['object_framework','{framework}']);"
        );
        assert!(Rules::parse([source.as_bytes()]).is_ok());
        let wrong = source.replace(&format!("'{framework}'"), &format!("'{other}'"));
        assert!(Rules::parse([wrong.as_bytes()]).is_err());
    }
}

const TYPES: &str = include_str!("../fixtures/typeops/Local/Types.pt");
const RULES: &str = include_str!("../fixtures/typeops/Local/Rules.pt");

#[test]
fn static_operators_are_local_to_their_module_set() {
    let compile = |source: &str| Rules::parse([source.as_bytes(), TYPES.as_bytes()]).unwrap();
    let mut ws = Workspace::default();
    ws.insert(
        "client.pl",
        include_str!("../fixtures/typeops/client.pl").into(),
    );
    let baseline = ws.analyze();
    assert!(!baseline["client.pl"].issues().is_empty());
    ws.set_rules(compile(RULES));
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
    misses.set_rules(compile(RULES));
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
    let changed = RULES.replace("nullable(field", "defined_type(field");
    ws.set_rules(compile(&changed));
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
        ("Kataron::Meta::Seq::final_item", "type", true),
        ("Kataron::Meta::Seq::final_item", "literal", false),
        ("Kataron::Meta::Seq::final_item", "integer", false),
        ("Kataron::Meta::Seq::range", "type", false),
        ("Local::absent", "type", false),
        ("Local::size", "type", false),
    ] {
        let manifest = json!({"version":2,"rules":[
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
fn static_provider_edits_are_shared_with_workspace_analysis() {
    let mut w = Workspace::default();
    w.insert("Types.pt", TYPES.into());
    w.insert("Rules.pt", RULES.into());
    w.insert(
        "client.pl",
        include_str!("../fixtures/typeops/client.pl").into(),
    );
    let mut state = w.snapshot();
    assert!(codes(&w).is_empty(), "{:?}", w.analyze());
    w.insert(
        "Rules.pt",
        RULES.replace("nullable(field", "defined_type(field"),
    );
    state.update(&w, "Rules.pt");
    assert_eq!(state.reports(), &w.analyze());
    assert!(
        state.reports()["client.pl"]
            .symbols()
            .iter()
            .any(|s| s.name == "$tag" && s.notation() == "Str")
    );
}

#[test]
fn reject_executable_or_unbound_provider_terms() {
    for bad in [
        "BEGIN { die }",
        "sub f { die }",
        "def bad: Rule = rule(['call','forged']);",
        "def bad: Rule = rule(['result','?free']);",
        "def bad: Rule = rule(['result', system('bad')]);",
        "def bad: Rule = rule(['result','Int']) || die;",
        "def bad: Rule = rule(['IsSubtype','Int','Str']);",
    ] {
        let text = format!("package Bad; {bad}");
        assert!(Rules::parse([text.as_bytes()]).is_err(), "{bad}");
    }
}

#[test]
fn static_functions_build_validated_clauses_and_ground_goals() {
    let source = r#"package Local::Test;
use Kataron::Meta::Rule qw(fact result_for);
use Kataron::Meta::Theory qw(unary_goal);
def Printed = fact('Printable', 'Int');
def Answer: Rule = result_for('Local::answer', 'Int');
def requested = unary_goal('Printable', 'Int');
def nested($name: Str): Rule = rule(['wrapped', ['tag', $name, $name]]);
def Wrapped: Rule = nested('a], [call, x');
def Check: Goal = goal(['wrapped', ['tag', 'a], [call, x', 'a], [call, x']]);
"#;
    let theory = rules(source);
    let proofs = theory.proofs().unwrap();
    assert_eq!(proofs.len(), 2);
    Rules::replay([source.as_bytes()], &proofs).unwrap();
    let mut w = Workspace::default();
    w.set_rules(theory);
    w.insert(
        "client.pl",
        "def p: Printable<Int> = auto_prove(); my $x: Int = Local::answer();".into(),
    );
    assert!(codes(&w).is_empty(), "{:?}", w.analyze());
    w.insert("client.pl", "my $x: Str = Local::answer();".into());
    assert_eq!(codes(&w), ["TypeMismatch"]);
}

#[test]
fn constructed_rules_cannot_forge_observations_or_capture_free_slots() {
    for bad in [
        "def Forged: Rule = fact('call', 'Local::x');",
        "def Forged = binary_fact('IsSubtype', 'Int', 'Str');",
        "def Free = fact('Printable', '?x');",
        "def Free = unary_goal('Printable', '?x');",
        "def Wrong = fact('Printable', 1);",
        "def Wrong($n: Int): Rule = rule(['r', $n]);",
        "def Free($name: Str): Rule = rule(['r', $free]);",
        "def Wrong: Goal = fact('Printable', 'Int');",
    ] {
        let text = format!(
            "package Bad; use Kataron::Meta::Rule qw(fact binary_fact); use Kataron::Meta::Theory qw(unary_goal); {bad}"
        );
        assert!(Rules::parse([text.as_bytes()]).is_err(), "{bad}");
    }
    let mut w = Workspace::default();
    w.insert(
        "bad.pl",
        "use Kataron::Meta::Rule qw(fact); sub f { def Local = fact('Printable', 'Int'); }".into(),
    );
    assert!(codes(&w).contains(&"InvalidType"));
}

#[test]
fn rule_and_goal_bindings_are_first_class_without_registering_nested_terms() {
    let source = r#"package Local::Theory;
def Keep($rule: Rule): Rule = $rule;
def Request($goal: Goal): Goal = $goal;
def Original = rule(['Printable', 'Int']);
def Target = goal(['Printable', 'Int']);
def Alias: Rule = Keep(Original);
def Reused: Goal = Request(Target);
def Packet = (rule(['Hidden','Int']), goal(['Missing','Int']));
"#;
    let proofs = rules(source).proofs().unwrap();
    assert_eq!(proofs.len(), 1);
    assert_eq!(
        proofs[0].steps[0].rule.as_deref(),
        Some("Local::Theory::Original")
    );
    Rules::replay([source.as_bytes()], &proofs).unwrap();
    let missing = format!("{source} def Missing = goal(['Hidden','Int']);");
    assert!(
        Rules::parse([missing.as_bytes()])
            .and_then(|r| r.proofs())
            .is_err()
    );
    let wrong = format!("{source} def Bad = Keep(Target);");
    assert!(Rules::parse([wrong.as_bytes()]).is_err());
}

#[test]
fn bundled_modules_check_together_without_rule_name_overrides() {
    let output = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .args([
            "check",
            "--no-project-rules",
            "--strict",
            "--json",
            "ext/stdlib",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["files"].as_u64().unwrap() >= 35);
    assert_eq!(report["diagnostics"], json!([]));
}

#[test]
fn project_replay_resolves_the_exact_defining_package() {
    let a = br#"package North::Model;
        use Kataron::Meta::Rule qw(fact);
        def version = fact('edition', 'north');
        def check_north = goal(['edition','north']);"#
        .as_slice();
    let b = br#"package South::Model;
        def version = rule(['edition','south']);
        def both = rule(['connected','yes'], ['edition','north'], ['edition','south']);
        def check_both = goal(['connected','yes']);"#
        .as_slice();
    let theory = Rules::parse([a, b]).unwrap();
    let proofs = theory.proofs().unwrap();
    let steps = &proofs[0].steps;
    assert_eq!(
        steps
            .iter()
            .map(|s| s.rule.as_deref().unwrap())
            .collect::<Vec<_>>(),
        [
            "North::Model::version",
            "South::Model::version",
            "South::Model::both"
        ]
    );
    Rules::replay([b, a, a], &proofs).unwrap();
    assert_eq!(
        serde_json::to_value(Rules::parse([b, a]).unwrap().proofs().unwrap()).unwrap(),
        serde_json::to_value(&proofs).unwrap()
    );
    for label in ["version", "South::Model::version", "Unknown::version"] {
        let mut changed = proofs.clone();
        changed[0].steps[0].rule = Some(label.into());
        assert!(theory.verify(&changed).is_err());
        assert!(Rules::replay([a, b], &changed).is_err());
    }
    // Same short name and same facts cannot stand in for the missing module.
    let other = String::from_utf8_lossy(a).replace("North::", "East::");
    assert!(Rules::replay([other.as_bytes(), b], &proofs).is_err());
}

#[test]
fn explicit_labels_are_stable_and_conflicts_point_to_the_rule() {
    let a = "package A; def one = rule('api/v1', ['value','x']); def g = goal(['value','x']);";
    let b = "package B; def first = rule(['other']); def two = rule('api/v1', ['value','y']);";
    let proofs = rules(a).proofs().unwrap();
    assert_eq!(proofs[0].steps[0].rule.as_deref(), Some("api/v1"));
    Rules::replay([a.replace("one =", "renamed =").as_bytes()], &proofs).unwrap();
    assert!(Rules::parse([a.as_bytes(), b.as_bytes()]).is_err());
    assert!(
        Rules::parse([b"package B; def fake = rule('A::one', ['value','x']);".as_slice()]).is_err()
    );
    let mut w = Workspace::default();
    w.insert("A.pt", a.into());
    w.insert("B.pt", b.into());
    let reports = w.analyze();
    let issue = &reports["B.pt"].issues()[0];
    assert_eq!(issue.code, "InvalidRule");
    assert_eq!(&b[issue.span.clone()], "two");
    assert!(issue.message.contains("api/v1"));
}

#[test]
fn package_blocks_bind_rules_and_axiom_operands_in_their_own_scope() {
    let mut w = Workspace::default();
    w.insert(
        "proofs.pl",
        r#"
        def version = rule(['Current','Bool']);
        package Left {
            def Item = Int;
            impl Ready<Item> = axiom();
            def version = rule(['Current','Int']);
            def p: Current<Int> = auto_prove();
            def q: Ready<Int> = auto_prove();
        }
        package Right {
            def Item = Str;
            impl Ready<Item> = axiom();
            def version = rule(['Current','Str']);
            def p: Current<Str> = auto_prove();
            def q: Ready<Str> = auto_prove();
        }
        def current: Current<Bool> = auto_prove();
    "#
        .into(),
    );
    let r = w.analyze();
    assert!(
        r["proofs.pl"].issues().is_empty(),
        "{:?}",
        r["proofs.pl"].issues()
    );
    let labels = r["proofs.pl"]
        .evidence()
        .iter()
        .filter_map(|e| e.steps.last()?.rule.as_deref())
        .collect::<Vec<_>>();
    for pkg in ["Left", "Right", "main"] {
        assert!(
            labels.contains(&format!("{pkg}::version").as_str()),
            "{labels:?}"
        );
    }
    for pkg in ["Left", "Right"] {
        assert!(
            labels
                .iter()
                .any(|id| id.starts_with(&format!("{pkg}::impl "))),
            "{labels:?}"
        );
    }
    w.insert(
        "duplicate.pl",
        "package Left; def version = rule(['Current','Num']);".into(),
    );
    assert!(codes(&w).contains(&"InvalidRule"));
}

#[test]
fn edited_builtin_plans_are_linked_for_diagnostics_only() {
    let path = "Kataron/Perl/Rules.pt";
    let original = include_str!("../../ext/stdlib/Kataron/Perl/Rules.pt");
    let mut w = Workspace::default();
    w.insert(path, original.into());
    w.insert("user.pl", "my $n: Int = length('ab');".into());
    let mut state = w.snapshot();
    assert!(state.reports()[path].issues().is_empty());
    for (broken, token) in [
        (
            original.replace("'text_length'", "'measure_audit'"),
            "measure_audit",
        ),
        (
            original.replace(
                "['operand', 'scalar'], ['fact', 'text_length']",
                "['unknown_action']",
            ),
            "unknown_action",
        ),
        (
            original.replace("'first_or_topic', 'result'", "'integer:2', 'result'"),
            "result",
        ),
    ] {
        w.insert(path, broken.clone());
        state.update(&w, path);
        assert_eq!(state.reports(), &w.analyze());
        let issue = &state.reports()[path].issues()[0];
        assert_eq!(issue.code, "InvalidRule");
        assert_eq!(&broken[issue.span.clone()], token);
        assert!(issue.message.contains("length"));
    }
    w.insert(
        path,
        original
            .replace("['fact', 'text_length']", "['core_only']")
            .replace(
                ", ['result', 'Kataron::Perl::Scalar::length_result', 'first_or_topic', 'result']",
                "",
            ),
    );
    state.update(&w, path);
    assert_eq!(state.reports(), &w.analyze());
    for r in state.reports().values() {
        assert!(r.issues().is_empty(), "{:?}", r.issues());
    }
}

#[test]
fn edited_provider_bindings_are_linked_without_installing_them() {
    let path = "Kataron/Provider/Bindings.pt";
    let original = include_str!("../../ext/stdlib/Kataron/Provider/Bindings.pt");
    let mut w = Workspace::default();
    w.insert(path, original.into());
    w.insert("user.pl", "my $n: Int = Scalar::Util::refaddr(+{});".into());
    let mut state = w.snapshot();
    assert!(state.reports().values().all(|r| r.issues().is_empty()));
    for (broken, token) in [
        (
            original.replace("Projection::method_result", "Projection::getter"),
            "method",
        ),
        (
            original.replace(
                "'weak reference', 'Kataron::Meta::Type::nullable', 'type:1'",
                "'weak reference', 'Kataron::Meta::Type::nullable', 'type:2'",
            ),
            "write",
        ),
        (
            original.replace("'method', 'new_file'", "'function', 'new_file'"),
            "IO::File::new",
        ),
        (
            original.replace(
                "'numeric', 'Kataron::Meta::Type::defined_type'",
                "'numeric', 'Kataron::Provider::Projection::getter'",
            ),
            "on_true",
        ),
    ] {
        w.insert(path, broken.clone());
        state.update(&w, path);
        assert_eq!(state.reports(), &w.analyze());
        let issue = &state.reports()[path].issues()[0];
        assert_eq!(issue.code, "InvalidRule");
        assert_eq!(&broken[issue.span.clone()], token);
    }
    w.insert(
        path,
        original.replace("Scalar::Util::refaddr", "Local::address"),
    );
    state.update(&w, path);
    assert_eq!(state.reports(), &w.analyze());
    assert!(state.reports().values().all(|r| r.issues().is_empty()));
}
