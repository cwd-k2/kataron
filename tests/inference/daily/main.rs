use kataron::{Report, Workspace};

fn analyze(src: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("daily.pl", src.to_owned());
    w.analyze().remove("daily.pl").unwrap()
}

fn types(r: &Report, expected: &[(&str, &str)]) {
    for &(name, ty) in expected {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap_or_else(|| panic!("no declaration for {name}"));
        assert_eq!(s.notation(), ty, "{name}");
    }
}

mod coercion;
mod libraries;
mod lists;
mod records;
mod scripts;
mod specialization;
mod streams;
mod unpack;
