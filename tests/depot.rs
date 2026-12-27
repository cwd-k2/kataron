//! Run the same checker a user installs. Check declarations as well as
//! diagnostics: a clean exit alone does not promise complete inference.
use kataron::Workspace;
use std::{path::Path, process::Command};

#[test]
fn check_all_sources_without_overrides() {
    let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .args([
            "check",
            "--strict",
            "--types",
            "--json",
            "--no-project-rules",
            "example/depot",
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(out.status.success(), "{}", report["diagnostics"]);
    assert_ne!(report["inferenceComplete"], false);
    assert_eq!(report["errors"], 0);
    assert_eq!(report["unchecked"], 0);
    assert!(report["files"].as_u64().unwrap() >= 53);
    let types = report["types"].as_array().unwrap();
    assert!(types.len() > 700);
    for entry in types {
        let ty = entry["type"].as_str().unwrap();
        assert!(!ty.contains("Unchecked") && !ty.contains("Any"), "{entry}");
    }
}

#[test]
fn shared_contract_and_body_edits_agree_with_a_fresh_solve() {
    let mut ws = Workspace::default();
    kataron_project::load(&mut ws, Path::new("example/depot")).unwrap();
    let mut state = ws.snapshot();
    for (file, was, now, code) in [
        (
            "Stock/Allocation.pm",
            "'Depot::Stock::Deferred' => sub",
            "'Depot::Stock::Missing' => sub",
            "NonExhaustive",
        ),
        ("Model.pm", "units: Int", "units: Str", "TypeMismatch"),
        (
            "Report/Invoice.pm",
            "->{returned}",
            "->{retruned}",
            "UnknownField",
        ),
        (
            "Stock/Reservation.pm",
            " = $next;",
            " = 1.25;",
            "TypeMismatch",
        ),
        (
            "Sales/Pricing.pm",
            "return $price -",
            "say $price; return $price -",
            "EffectMismatch",
        ),
        (
            "Sales/Account.pm",
            "blocked => 0",
            "missing => 0",
            "MissingField",
        ),
    ] {
        let path = Path::new("example/depot/lib/Depot")
            .join(file)
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let source = ws.docs[&path].text.clone();
        assert!(source.contains(was));
        for broken in [true, false] {
            ws.insert(
                &path,
                if broken {
                    source.replacen(was, now, 1)
                } else {
                    source.clone()
                },
            );
            state.update(&ws, &path);
            let fresh = ws.analyze();
            assert_eq!(state.reports().len(), fresh.len());
            for (file, r) in &fresh {
                let current = &state.reports()[file];
                assert!(current == r, "stale report: {file} after {path}");
                assert!(current.inference_complete());
            }
            let problems = fresh
                .values()
                .flat_map(|r| r.issues())
                .map(|d| d.code)
                .collect::<Vec<_>>();
            if broken {
                assert!(problems.contains(&code), "{path}: {problems:?}");
            } else {
                assert!(problems.is_empty(), "{path}: {problems:?}");
            }
        }
    }
}
