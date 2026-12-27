use kataron::{Workspace, workspace::Snapshot};

fn compare(w: &Workspace, s: &Snapshot, expected: &[&str]) {
    assert_eq!(
        s.rechecked(),
        &expected
            .iter()
            .map(|p| p.to_string())
            .collect::<std::collections::BTreeSet<_>>()
    );
    let all = w.analyze();
    assert!(s.reports().keys().eq(all.keys()));
    for (path, r) in all {
        assert_eq!(s.reports()[&path], r, "{path}");
    }
}

mod dependencies;
mod dispatch;
mod evidence;
mod forwarding;
