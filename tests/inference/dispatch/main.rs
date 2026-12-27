use kataron::{Report, Workspace};

fn analyze(s: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("test.pl", s.into());
    w.analyze().remove("test.pl").unwrap()
}

fn inferred(r: &Report, name: &str, want: &str) {
    let s = r
        .symbols()
        .iter()
        .find(|s| s.name == name && s.declaration)
        .unwrap();
    assert_eq!(s.notation(), want, "{name}: {:?}", r.issues());
}

mod forwarding;
mod guarded_reads;
mod guards;
mod records;
mod resolution;
