//! Reproducible local performance and precision smoke test, without CPAN.
use kataron::Workspace;
use std::time::Instant;
fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .map_or(500, |s| s.parse().expect("number of module/client pairs"));
    assert!(count > 0);
    let mut w = Workspace::default();
    let cold = Instant::now();
    let module = |i: usize, ty: &str| {
        format!(
            "package Local::M{i}; our @EXPORT_OK = qw(Id); def Id: Type = {ty}; sub get_{i}[Pure]($n: Id): Id {{ $n }} 1;"
        )
    };
    for i in 0..count {
        w.insert(&format!("M{i}.pm"), module(i, "Int"));
        w.insert(
            &format!("C{i}.t"),
            format!("use Local::M{i} qw(Id); my $v: Id = Local::M{i}::get_{i}(42);"),
        );
    }
    let mut s = w.snapshot();
    let load = cold.elapsed();
    let baseline = s
        .reports()
        .values()
        .map(|r| r.issues().len())
        .sum::<usize>();
    assert_eq!(baseline, 0);
    let mut edits = vec![];
    for i in 0..40 {
        let t = Instant::now();
        w.insert("M0.pm", module(0, if i % 2 == 0 { "Str" } else { "Int" }));
        s.update(&w, "M0.pm");
        edits.push(t.elapsed());
        assert_eq!(s.rechecked().len(), 2);
        assert_eq!(s.reports()["C0.t"].issues().len(), usize::from(i % 2 == 0));
    }
    edits.sort();
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|s| s.starts_with("VmHWM:"))
                .map(str::to_string)
        });
    println!(
        "files={} cold={load:?} rechecked={} median={:?} p95={:?} false_positives={baseline} detected=20/20 {}",
        2 * count,
        s.rechecked().len(),
        edits[19],
        edits[37],
        rss.unwrap_or_default()
    );
    for (file, report) in w.analyze() {
        assert_eq!(s.reports()[&file].issues(), report.issues());
        assert_eq!(s.reports()[&file].symbols(), report.symbols())
    }
}
