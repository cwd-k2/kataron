use kataron::Workspace;

#[test]
fn a_paired_body_branches_on_the_remaining_argument_count() {
    let fixed = "$self: Str, $key: Str";
    let optional = "$self: Str, $key: Str = undef";
    let rest = "$self: Str, $key: Str, @rest: Str";
    for (args, body, fails) in [
        (
            fixed,
            "my $s=shift; return 'keys' if @_ == 0; return 7",
            false,
        ),
        (
            fixed,
            "my $s=shift @_; return 'keys' unless @_; return 7",
            false,
        ),
        (fixed, "my $s=shift; return @_ != 1 ? 'bad' : 7", false),
        (
            fixed,
            "my ($s)=@_; if (2 <= @_) { return 7 } else { return 'bad' }",
            false,
        ),
        (
            fixed,
            "my $s=shift; my $k=shift; return 'bad' if @_; return 7",
            false,
        ),
        (
            fixed,
            "my $s=shift; return 'bad' if 1 == @_; return 7",
            true,
        ),
        (
            optional,
            "my $s=shift; return 'keys' if @_ == 0; return 7",
            true,
        ),
        (
            optional,
            "my $s=shift; return 'bad' if @_ > 1; return 7",
            false,
        ),
        (
            optional,
            "my $s=shift; return 'bad' if 1 >= @_; return 7",
            true,
        ),
        (rest, "my $s=shift; return 'bad' if @_ < 1; return 7", false),
        (rest, "my $s=shift; return 'bad' if 2 == @_; return 7", true),
        (rest, "my $s=shift; return 'bad' if @_ != 2; return 7", true),
        (
            fixed,
            "my $s=shift; @_ = (); return 'bad' unless @_; return 7",
            true,
        ),
        (
            fixed,
            "my $s=shift; my $a=\\@_; pop @$a; return 'bad' unless @_; return 7",
            true,
        ),
        (
            fixed,
            "my $s=shift; return 'bad' if @_ == @other; return 7",
            true,
        ),
    ] {
        let mut w = Workspace::default();
        w.insert("T.pt", format!("package T; sub pick({args}): Int;"));
        w.insert("T.pm", format!("package T; sub pick {{ {body} }}"));
        let r = w.analyze();
        assert!(r["T.pt"].issues().is_empty(), "{args}");
        let issues = r["T.pm"].issues();
        assert_eq!(
            issues
                .iter()
                .any(|d| d.code == "TypeMismatch" && d.message.contains("return:")),
            fails,
            "{args} {body}: {issues:?}"
        );
        if !fails {
            assert!(issues.is_empty(), "{body}: {issues:?}");
        }
    }
}

#[test]
fn changing_required_to_optional_reopens_the_key_enumeration_path() {
    let mut w = Workspace::default();
    let required = "package T; sub pick($self: Str,$key: Str): Context<Int, Array<Int>>;";
    w.insert("T.pt", required.into());
    w.insert(
        "T.pm",
        "package T; sub pick { my $self=shift; return ('key') if @_ == 0; return 7 }".into(),
    );
    w.insert("client", "my $v=T::pick('T');".into());
    let mut s = w.snapshot();
    for optional in [false, true, false] {
        w.insert(
            "T.pt",
            if optional {
                required.replace("$key: Str", "$key: Str = undef")
            } else {
                required.into()
            },
        );
        s.update(&w, "T.pt");
        assert_eq!(s.reports(), &w.analyze());
        let r = s.reports();
        assert_eq!(
            r["client"]
                .issues()
                .iter()
                .any(|e| e.code == "ArityMismatch"),
            !optional,
            "{:?}",
            r["client"].issues()
        );
        assert_eq!(
            r["T.pm"].issues().iter().any(|e| e.code == "TypeMismatch"),
            optional,
            "{:?}",
            r["T.pm"].issues()
        );
    }
}
