//! Exercise a common nominal model across Perl implementations and external interfaces.
use kataron::{Report, Workspace};

fn analyze(source: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("main.pl", source.into());
    w.analyze().remove("main.pl").unwrap()
}

fn inferred(report: &Report, expected: &[(&str, &str)]) {
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for &(name, ty) in expected {
        let symbol = report
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(symbol.notation(), ty, "{name}");
    }
}

const USER: &str = r#"
    package App::User {
        use Mouse;
        has id => (is => 'ro', isa => 'Int', required => 1);
        has name => (is => 'rw', isa => 'Str', required => 1);
        has parent => (is => 'ro', isa => __PACKAGE__);
        sub copy($self): __CLASS__ { ref($self)->new(id => $self->id, name => $self->name) }
        sub fixed($self): __PACKAGE__ { __PACKAGE__->new(id => $self->id, name => $self->name) }
        __PACKAGE__->meta->make_immutable;
    }
    package App::Admin { use Mouse; extends 'App::User'; }
    my $user = App::Admin->new(id => 1, name => 'A');
"#;

fn has_issue(source: &str, code: &str) {
    let report = analyze(source);
    assert!(
        report.issues().iter().any(|d| d.code == code),
        "{source}: {:?}",
        report.issues()
    );
}

mod construction;
mod identity;
mod roles;
mod unions;
