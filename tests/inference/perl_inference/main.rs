use kataron::Workspace;

fn check(source: &str) -> kataron::Report {
    let mut w = Workspace::default();
    w.insert("test", source.into());
    w.analyze().remove("test").unwrap()
}

mod arguments;
mod expressions;
mod mutation;
mod standard_library;
