#[path = "../common/application.rs"]
mod application;

#[test]
fn independently_check_each_adoption_level() {
    application::strict("example/tools/review.pl", 1, 10);
    application::strict("example/tools/png", 3, 20);
    application::strict("example/tools/access", 3, 10);
    application::strict("example/tools/reconcile", 1, 30);
}

#[test]
fn break_and_repair_real_tool_boundaries() {
    application::edits(
        "example/tools",
        &[
            ("png/PNGHeader.pm", "== 33", "== 16", "TypeMismatch"),
            (
                "png/budget.pl",
                "!ref $result",
                "ref $result",
                "TypeMismatch",
            ),
            (
                "review.pl",
                "$plus + $minus",
                "$plus + $name",
                "TypeMismatch",
            ),
            (
                "access/lib/AccessLog.pt",
                "bytes: Int | Undef",
                "bytes: Int",
                "TypeMismatch",
            ),
            (
                "access/summary.pl",
                "->{status}",
                "->{stats}",
                "UnknownField",
            ),
            (
                "reconcile/check.pl",
                "unless @fields == 3",
                "unless @fields == 2",
                "TypeMismatch",
            ),
            (
                "reconcile/check.pl",
                "my $delta =",
                "say $paid; my $delta =",
                "EffectMismatch",
            ),
            (
                "reconcile/check.pl",
                "unless defined $due",
                "unless defined $paid",
                "TypeMismatch",
            ),
        ],
    );
}

#[test]
fn access_log_keeps_its_inferred_result_when_the_contract_is_removed() {
    let mut ws = kataron::Workspace::default();
    kataron_project::load(&mut ws, std::path::Path::new("example/tools/access")).unwrap();
    let path = |name: &str| ws.docs.keys().find(|p| p.ends_with(name)).unwrap().clone();
    let module = path("AccessLog.pm");
    let contract = path("AccessLog.pt");
    let text = ws.docs[&contract].text.clone();
    let mut state = ws.snapshot();
    for annotated in [false, true] {
        if annotated {
            ws.insert(&contract, text.clone());
        } else {
            ws.docs.remove(&contract);
        }
        application::update(&ws, &mut state, &contract);
        let signature = state.reports()[&module]
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "parse")
            .unwrap()
            .notation();
        let argument = if annotated { "Str" } else { "Unchecked" };
        assert_eq!(
            signature,
            format!("[Pure]({argument}) -> +{{ bytes: Int | Undef, status: Str }} | Undef")
        );
    }
}
