//! Benchmark edits of an existing application without writing its sources.
//! Counts describe coverage. The CLI owns the independent strict exit policy.
use kataron::Workspace;
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

// Linux updates these counters at scheduling boundaries. They describe
// the current thread, not time spent in a particular analysis phase.
fn scheduler() -> Option<(u64, u64)> {
    let raw = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let mut fields = raw.split_whitespace();
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

fn measure<T>(trace: bool, step: usize, mode: &str, run: impl FnOnce() -> T) -> (T, Duration) {
    let before = trace.then(scheduler).flatten();
    let start = Instant::now();
    let result = run();
    let elapsed = start.elapsed();
    if trace {
        let delta = before.and_then(|(cpu, wait)| {
            let (end_cpu, end_wait) = scheduler()?;
            Some((end_cpu.checked_sub(cpu)?, end_wait.checked_sub(wait)?))
        });
        eprint!("step={step} mode={mode} wall_ns={}", elapsed.as_nanos());
        if let Some((cpu, wait)) = delta {
            eprint!(" cpu_ns={cpu} runqueue_ns={wait}");
        }
        eprintln!();
    }
    (result, elapsed)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [file, old, new, paths @ ..] = args.as_slice() else {
        panic!("expected FILE OLD NEW ROOT [ENTRY ...]");
    };
    let unchanged = std::env::var_os("KATARON_BENCH_UNCHANGED").is_some();
    assert!(!paths.is_empty() && !old.is_empty() && (old == new) == unchanged);
    let file = Path::new(file)
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let start = Instant::now();
    let mut ws = Workspace::default();
    for path in paths {
        kataron_project::load(&mut ws, Path::new(path)).unwrap();
    }
    let mut state = ws.snapshot();
    let cold = start.elapsed();
    let mut counts = BTreeMap::new();
    let mut incomplete = 0;
    for report in state.reports().values() {
        incomplete += usize::from(!report.inference_complete());
        for issue in report.issues() {
            *counts.entry(issue.code).or_insert(0) += 1;
        }
    }
    println!(
        "files={} cold={cold:?} incomplete={incomplete} issues={counts:?}",
        state.reports().len()
    );
    let good = ws.docs[&file].text.clone();
    assert_eq!(good.matches(old).count(), 1, "edit anchor must be unique");
    let broken = good.replacen(old, new, 1);
    // Opt in to paired comparisons. Both paths include the same edit
    // parse and build a snapshot. The other documents are already parsed.
    let trace = std::env::var_os("KATARON_BENCH_TRACE").is_some();
    let paired = std::env::var_os("KATARON_BENCH_PAIRED").is_some();
    // Use an independent input buffer. Re-inserting into ws after the
    // incremental pass would measure an unchanged save on the full path.
    let mut reference = paired.then(|| ws.clone());
    let mut full_times = Vec::new();
    let mut times = Vec::new();
    let mut files = Vec::new();
    for step in 0..20 {
        let replacement = if step % 2 == 0 { &broken } else { &good };
        let (_, elapsed) = measure(trace, step, "edit", || {
            ws.insert(&file, replacement.clone());
            state.update(&ws, &file);
        });
        times.push(elapsed);
        files.push(state.rechecked().len());
        if unchanged {
            assert!(state.rechecked().is_empty());
        }
        if paired || step < 2 {
            let (fresh, elapsed) = measure(trace, step, "fresh", || {
                if let Some(other) = &mut reference {
                    other.insert(&file, replacement.clone());
                    other.snapshot()
                } else {
                    ws.snapshot()
                }
            });
            full_times.push(elapsed);
            assert_eq!(state.reports().len(), fresh.reports().len());
            for (name, report) in fresh.reports() {
                assert!(
                    state.reports().get(name) == Some(report),
                    "stale report for {name} at edit {step}"
                );
            }
        }
        if step < 2 {
            let mut changed = BTreeMap::new();
            for issue in state.reports().values().flat_map(|r| r.issues()) {
                *changed.entry(issue.code).or_insert(0) += 1;
            }
            println!("step={step} issues={changed:?}");
            if step == 1 {
                assert_eq!(counts, changed, "repair did not restore baseline");
            }
        }
    }
    times.sort();
    if paired {
        full_times.sort();
        println!(
            "edit_median={:?} full_median={:?} full_p95={:?}",
            times[9], full_times[9], full_times[18]
        );
    }
    println!(
        "p95={:?} rechecked={}..{}",
        times[18],
        files.iter().min().unwrap(),
        files.iter().max().unwrap()
    );
    if let Ok(status) = std::fs::read_to_string("/proc/self/status")
        && let Some(peak) = status.lines().find(|s| s.starts_with("VmHWM:"))
    {
        println!("{peak}");
    }
}
