//! Run the same checker a user installs. Check declarations as well as
//! diagnostics: a clean exit alone does not promise complete inference.
use kataron::Workspace;
use std::{path::Path, process::Command};

pub fn strict(root: &str, files: u64, declarations: usize) {
    let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .args([
            "check",
            "--strict",
            "--types",
            "--json",
            "--no-project-rules",
            root,
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(out.status.success(), "{}", report["diagnostics"]);
    assert_ne!(report["inferenceComplete"], false);
    assert_eq!(report["errors"], 0);
    assert_eq!(report["unchecked"], 0);
    assert!(report["files"].as_u64().unwrap() >= files);
    let types = report["types"].as_array().unwrap();
    assert!(types.len() >= declarations);
    for entry in types {
        let ty = entry["type"].as_str().unwrap();
        assert!(!ty.contains("Unchecked") && !ty.contains("Any"), "{entry}");
    }
}

pub fn edits(root: &str, cases: &[(&str, &str, &str, &str)]) {
    let mut ws = Workspace::default();
    kataron_project::load(&mut ws, Path::new(root)).unwrap();
    let mut state = ws.snapshot();
    assert!(
        state
            .reports()
            .values()
            .all(|r| r.inference_complete() && r.issues().is_empty())
    );
    for &(file, was, now, code) in cases {
        let path = Path::new(root)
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
            update(&ws, &mut state, &path);
            let problems = state
                .reports()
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

pub fn update(ws: &Workspace, state: &mut kataron::workspace::Snapshot, path: &str) {
    state.update(ws, path);
    let fresh = ws.analyze();
    assert_eq!(fresh.len(), state.reports().len());
    for (file, report) in &fresh {
        assert!(
            report == &state.reports()[file],
            "stale report: {file} after {path}"
        );
        assert!(report.inference_complete());
    }
}
