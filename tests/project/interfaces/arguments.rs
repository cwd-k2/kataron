use super::inferred;
use kataron::Workspace;

#[test]
fn variadic_interface_bodies_see_an_optional_tail_after_the_required_prefix() {
    let mut w = Workspace::default();
    w.insert(
        "T.pt",
        r#"package T;
        sub first(@n: Int): Int;
        sub tail($class: Str, @n: Int): Int;
        sub unpacked($class: Str, @n: Int): Int;
        sub positional($class: Str, @n: Int): Int;
        sub relay($class: Str, @n: Int): Int;
        sub only($n: Int): Int;
    "#
        .into(),
    );
    w.insert(
        "T.pm",
        r#"package T;
        sub first { shift }
        sub tail { my $self=shift; shift }
        sub unpacked { my ($class,@lines)=@_; return $lines[0] }
        sub positional { return $_[1] }
        sub relay { my $self=shift; only(@_) }
        sub only { 1 }
    "#
        .into(),
    );
    let mut state = w.snapshot();
    let report = &state.reports()["T.pm"];
    inferred(report, "@lines", "Array<Int>");
    inferred(report, "$class", "Str");
    assert_eq!(
        report
            .issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        4,
        "{:?}",
        report.issues()
    );
    assert!(
        report
            .issues()
            .iter()
            .any(|d| d.code == "Unchecked" && d.message.contains("argument count"))
    );
    w.insert(
        "T.pm",
        r#"package T;
        sub first { shift // 0 }
        sub tail { my $self=shift; shift // 0 }
        sub unpacked { my ($class,@lines)=@_; return $lines[0] // 0 }
        sub positional { return $_[1] // 0 }
        sub relay { tail(@_) }
        sub only { 1 }
    "#
        .into(),
    );
    state.update(&w, "T.pm");
    assert_eq!(state.reports(), &w.analyze());
    let r = &state.reports()["T.pm"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn optional_arguments_may_be_absent_but_slurping_does_not_insert_undef() {
    let mut w = Workspace::default();
    w.insert(
        "Q.pt",
        r#"package Q;
        sub maybe($x: Str = undef): Str;
        sub mixed($x: Str = undef, @ns: Int): Str;
        sub unpack($x: Str = undef, @ns: Int): Str;
        sub last_value($x: Str, $n: Int = undef, @nums: Int): Int;
        sub at($x: Str = undef, @ns: Int): Str;
    "#
        .into(),
    );
    w.insert(
        "Q.pm",
        r#"package Q;
        sub maybe { shift }
        sub mixed { shift }
        sub unpack { my ($x,@values)=@_; return $x }
        sub last_value { pop }
        sub at { return $_[0] }
        maybe(); mixed(); unpack(); last_value('x'); at();
    "#
        .into(),
    );
    let reports = w.analyze();
    let r = &reports["Q.pm"];
    inferred(r, "$x", "Str | Undef");
    inferred(r, "@values", "Array<Int>");
    assert_eq!(r.issues().len(), 5, "{:?}", r.issues());
    assert!(
        r.issues()
            .iter()
            .all(|d| d.code == "TypeMismatch" && d.message.contains("return"))
    );
}

#[test]
fn fixed_arity_anchors_only_the_suffix_after_the_last_spread() {
    let mut w = Workspace::default();
    w.insert(
        "app.pl",
        r#"
sub triple($x:Str, $y:Str, $z:Int): Int { 1 }
triple(@ARGV, 'bad');
triple(@ARGV, 42, @ARGV, 1);
triple('x', @ARGV, 3, 'no');
triple('x', @ARGV, 1, 2, 3);
sub opt($x:Str, $y:Int=0): Int { 1 }
opt(@ARGV, 'ok');
"#
        .into(),
    );
    let reports = w.analyze();
    let issues = reports["app.pl"].issues();
    let inputs: Vec<_> = issues
        .iter()
        .filter(|i| i.code == "TypeMismatch")
        .map(|i| i.message.as_str())
        .collect();
    assert_eq!(inputs.len(), 3, "{issues:?}");
    assert_eq!(
        inputs
            .iter()
            .filter(|s| s.contains("argument 3 of triple"))
            .count(),
        2
    );
    assert_eq!(
        issues.iter().filter(|i| i.code == "ArityMismatch").count(),
        1
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("list expansion"))
            .count(),
        5
    );
}

#[test]
fn argument_copies_preserve_positions_without_sharing_array_mutations() {
    let mut w = Workspace::default();
    w.insert(
        "Rows.pt",
        r#"
package Rows;
sub copy($kind: Str, $id: Int, $note: Str = undef): Void;
sub relay($kind: Str, $id: Int, @items: Str): Void;
"#
        .into(),
    );
    w.insert(
        "Rows.pm",
        r#"
package Rows;
sub copy {
    my $kind = shift;
    my ($id, $note, $absent) = my @copy = @_;
    my @second = @copy;
    my $taken = shift @second;
    my ($next) = @second;
    my ($retained) = @copy;
    $copy[0] = 'changed';
    my ($after) = @copy;
    my ($source) = @_;
}
sub relay {
    my @args;
    my ($tag, $count, $item) = @args = @_;
    my ($again, $size, @tail) = @args;
    my $n = (@args = @_);
}
"#
        .into(),
    );
    let reports = w.analyze();
    let report = &reports["Rows.pm"];
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for (name, expected) in [
        ("$id", "Int"),
        ("$note", "Str | Undef"),
        ("$absent", "Undef"),
        ("$taken", "Int"),
        ("$next", "Str | Undef"),
        ("$retained", "Int"),
        ("$source", "Int"),
        ("$tag", "Str"),
        ("$count", "Int"),
        ("$item", "Str | Undef"),
        ("$again", "Str"),
        ("$size", "Int"),
        ("@tail", "Array<Str>"),
        ("$n", "Int"),
    ] {
        inferred(report, name, expected);
    }
    let after = report
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == "$after")
        .unwrap();
    assert!(after.notation().contains("Str"));
}
