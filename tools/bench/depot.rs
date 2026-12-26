//! Real Depot sources by default. Optional synthetic tariff consumers
//! exercise wide edits separately, without adding files to the application.
use kataron::{Reports, Workspace};
use std::{path::Path, time::Instant};

fn clean(reports: &Reports) {
    for (file, report) in reports {
        assert!(report.inference_complete(), "{file}");
        assert!(report.issues().is_empty(), "{file}: {:?}", report.issues());
        for symbol in report.symbols().iter().filter(|s| s.declaration) {
            let ty = symbol.notation();
            assert!(
                !ty.contains("Unchecked") && !ty.contains("Any"),
                "{file}: {ty}"
            );
        }
    }
}

// Vary both tier count and thresholds. All consumers use the same real
// model, reservation query, and callback type as the production reports.
fn tariff(index: usize) -> String {
    let mut text = format!(
        r#"package Tariff::Partner{index};
use v5.40;
use Kataron;
use Depot::Model qw(Order Line Item);
use Depot::Index;
use Depot::Sales::Pricing;
use Depot::Stock::Catalog;

sub handling[Pure]($grams: Int): Int {{
"#
    );
    for step in 1..=(20 + index % 20) {
        let max = step * (450 + index);
        let fee = 340 + step * (30 + index);
        text.push_str(&format!("    return {fee} if $grams <= {max};\n"));
    }
    text.push_str(
        r#"    return 8000;
}

sub weight[Pure]($line: Line): Int {
    return $line->{qty} * $line->{grams};
}

sub discount[Pure]($net: Int): Int {
"#,
    );
    for step in (1..=20).rev() {
        let min = step * (800 + index);
        text.push_str(&format!("    return {step} if $net >= {min};\n"));
    }
    text.push_str(
        r#"    return 0;
}

sub quote[Pure]($order: Order): Int {
    my $net = Depot::Sales::Pricing::subtotal($order);
    my $grams = Depot::Index::sum($order->{lines}, \&weight);
    return Depot::Sales::Pricing::unit($net, discount($net)) + handling($grams);
}

sub replenish[Pure]($item: Item): Int {
    my $target = $item->{reorder} - $item->{units} + $item->{held};
    return $target > 0 ? $target : 0;
}
1;
"#,
    );
    text
}

fn main() {
    let partners: usize = std::env::args().nth(1).map_or(0, |n| n.parse().unwrap());
    let start = Instant::now();
    let mut w = Workspace::default();
    let root = Path::new("example/depot").canonicalize().unwrap();
    kataron_project::load(&mut w, &root).unwrap();
    let lines: usize = w.docs.values().map(|d| d.text.lines().count()).sum();
    let mut extra = 0;
    for i in 0..partners {
        let src = tariff(i);
        extra += src.lines().count();
        w.insert(&format!("Tariff/Partner{i}.pm"), src);
    }
    let mut state = w.snapshot();
    let cold = start.elapsed();
    clean(state.reports());
    println!(
        "files={} app_lines={lines} synthetic_lines={extra} cold={cold:?}",
        w.docs.len()
    );

    for (module, before, after) in [
        ("Model", "units: Int", "units: Str"),
        ("Report/Invoice", "->{returned}", "->{unknown}"),
    ] {
        let file = root
            .join(format!("lib/Depot/{module}.pm"))
            .to_string_lossy()
            .into_owned();
        let source = w.docs[&file].text.clone();
        let mut timings = vec![];
        let mut touched = vec![];
        for step in 0..20 {
            let broken = step % 2 == 0;
            let text = if broken {
                source.replacen(before, after, 1)
            } else {
                source.clone()
            };
            let edit = Instant::now();
            w.insert(&file, text);
            state.update(&w, &file);
            timings.push(edit.elapsed());
            touched.push(state.rechecked().len());
            let failures = state
                .reports()
                .values()
                .filter(|r| !r.issues().is_empty())
                .count();
            if broken {
                assert!(failures > 0);
                if module == "Model" {
                    assert!(failures > partners);
                }
            } else {
                assert_eq!(failures, 0);
            }
            // Compare both sides of the first edit cycle outside the timer.
            if step < 2 {
                for (path, fresh) in w.analyze() {
                    let incremental = &state.reports()[&path];
                    assert!(fresh.issues() == incremental.issues(), "{path}");
                    assert!(fresh.symbols() == incremental.symbols(), "{path}");
                }
            }
        }
        timings.sort();
        println!(
            "{module} rechecked={}..{} p95={:?}",
            touched.iter().min().unwrap(),
            touched.iter().max().unwrap(),
            timings[18]
        );
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status")
        && let Some(peak) = status.lines().find(|s| s.starts_with("VmHWM:"))
    {
        println!("{peak}");
    }
}
