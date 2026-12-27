//! Reproducible local performance and precision smoke test, without CPAN.
use kataron::Workspace;
use std::time::Instant;
fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .map_or(500, |s| s.parse().expect("number of module/client pairs"));
    assert!(count > 0);
    if std::env::args().nth(2).as_deref() == Some("shared") {
        return shared_inputs(count);
    }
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

// Keep unrelated consumers in the same workspace to catch cold fallbacks.
fn shared_inputs(count: usize) {
    let start = Instant::now();
    let mut ws = Workspace::default();
    for i in 0..count {
        ws.insert(
            &format!("noise{i}.pm"),
            format!("package Noise{i}; sub fee($n:Int): Int {{ $n+1 }}"),
        );
    }
    ws.insert(
        "parents",
        "package A; sub fee {1} package B; sub fee {'bad'}".into(),
    );
    ws.insert("reader", "my $n: Int = Invoice->fee;".into());
    ws.insert(
        "consumer",
        "package Goods; use Mouse; with 'Priced';".into(),
    );
    ws.insert("use", "my $n: Int = Goods->new->amount;".into());
    ws.insert("proof", "def proof: Printable<Int> = auto_prove();".into());
    ws.insert("importer", "use Rates; my $v: Int = tax();".into());
    let series = [
        (
            "parent",
            "package Invoice; use parent 'A';",
            "package Invoice; use parent 'B';",
        ),
        (
            "role",
            "package Priced; use Mouse::Role; sub amount($self): Int { 1 }",
            "package Priced; use Mouse::Role; sub amount($self): Str {'bad'}",
        ),
        (
            "exports",
            "package Rates; use Exporter 'import'; our @EXPORT = qw(tax); sub tax(): Int { 1 } sub label(): Str {'a'}",
            "package Rates; use Exporter 'import'; our @EXPORT = qw(label); sub tax(): Int { 1 } sub label(): Str {'a'}",
        ),
        (
            "axiom",
            "impl Printable<Int> = axiom();",
            "impl Printable<Str> = axiom();",
        ),
    ];
    for (name, good, _) in series {
        ws.insert(name, good.into());
    }
    let mut state = ws.snapshot();
    println!("mixed files={} cold={:?}", ws.docs.len(), start.elapsed());
    assert!(state.reports().values().all(|r| r.issues().is_empty()));
    for edits in series.chunks(1).chain(std::iter::once(series.as_slice())) {
        let name = if edits.len() == 1 {
            edits[0].0
        } else {
            "batch"
        };
        let mut times = vec![];
        let mut files = 0;
        for i in 0..20 {
            let start = Instant::now();
            for &(path, good, bad) in edits {
                ws.insert(path, if i % 2 == 0 { bad } else { good }.into());
            }
            if edits.len() == 1 {
                state.update(&ws, name);
            } else {
                state.refresh(&ws);
            }
            times.push(start.elapsed());
            files = files.max(state.rechecked().len());
            assert!(state.rechecked().iter().all(|p| !p.starts_with("noise")));
            assert_eq!(
                state.reports().values().all(|r| r.issues().is_empty()),
                i % 2 == 1
            );
            if i < 2 {
                assert_eq!(state.reports(), &ws.analyze());
            }
        }
        times.sort();
        println!("{name} max_files={files} p95={:?}", times[18]);
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status")
        && let Some(peak) = status.lines().find(|s| s.starts_with("VmHWM:"))
    {
        println!("{peak}");
    }
}
