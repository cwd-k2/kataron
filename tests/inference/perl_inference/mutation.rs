use super::check;

#[test]
fn post_test_writes_precede_the_first_condition() {
    for (op, errors) in [("do { $i=1 } until $i", 0), ("$i=1 until $i", 1)] {
        let r = check(&format!("my $i; {op}; my $x: Int = $i;"));
        assert_eq!(r.issues().len(), errors, "{op} {:?}", r.issues());
    }
}

#[test]
fn guarded_index_usage_does_not_impose_numeric_arguments_on_other_paths() {
    let r = check(
        r"
        sub select_item {
            my ($key) = @_;
            my @a = (10, 20);
            return $a[$key] if $key =~ /^-?\d+$/;
            return 0;
        }
        my $s = select_item('fallback');
        my $i = select_item(1);
        my $bad: Int = 'bad';
    ",
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    assert!(!r.issues()[0].message.contains("select_item"));
}

#[test]
fn removing_from_an_undefined_lexical_vivifies_only_a_writable_reference() {
    for op in ["shift", "pop"] {
        let r = check(&format!(
            "my $items; my $first={op} @{{$items}}; my $rest=$items;"
        ));
        assert!(r.issues().is_empty(), "{:?}", r.issues());
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.name == "$first" && s.notation() == "Undef")
        );
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.name == "$rest" && s.ty == kataron::types::Ty::TupleRef(vec![]))
        );
        for value in ["my $items:Undef=undef", "my $items=1"] {
            let r = check(&format!("{value}; {op} @$items;"));
            assert!(
                r.issues().iter().any(|i| i.code == "TypeMismatch"),
                "{:?}",
                r.issues()
            );
        }
    }
}

#[test]
fn removing_from_conditional_references_joins_values_and_storage_separately() {
    for op in ["shift", "pop"] {
        let r = check(&format!(
            "my $r; my $copy=$r; my $first=rand() // {op} @$r; my $item={op} @$r; my $rest=$r; my $old=$copy;"
        ));
        assert!(r.issues().is_empty(), "{op}: {:?}", r.issues());
        for (name, ty) in [
            ("$old", "Undef"),
            ("$item", "Undef"),
            ("$rest", "TupleRef<>"),
        ] {
            assert!(
                r.symbols()
                    .iter()
                    .any(|s| s.declaration && s.name == name && s.notation() == ty),
                "{name}: {:?}",
                r.symbols()
            );
        }
        let r = check(&format!(
            "my $r=rand() ? [1,'end'] : undef; my $item={op} @$r; my $rest=$r;"
        ));
        assert!(r.issues().is_empty(), "{op}: {:?}", r.issues());
        assert!(
            r.symbols()
                .iter()
                .any(|s| s.name == "$rest" && s.ty.definitely_defined())
        );
        let r = check(&format!("my $r=rand() ? 'oops' : undef; {op} @$r;"));
        assert!(r.issues().iter().any(|d| d.code == "TypeMismatch"));
    }
}

#[test]
fn ambient_hash_read_proofs_expire_on_writes_calls_and_joins() {
    let report = |body: &str| {
        check(&format!(
            "sub take($v: Str): Str {{$v}} sub run {{ {body} }}"
        ))
    };
    for body in [
        "if ($ENV{ROOT}) {take($ENV{ROOT})}",
        "return take($ENV{ROOT}) if $ENV{ROOT};",
        "return unless defined $ENV{ROOT}; take($ENV{ROOT});",
        "if (!$ENV{ROOT}) {return} take($ENV{ROOT});",
        "if ($ENV{ROOT}) {my $n=1; take($ENV{'ROOT'})}",
    ] {
        let r = report(body);
        assert!(r.issues().is_empty(), "{body} {:?}", r.issues());
    }
    for body in [
        "if ($ENV{ROOT}) {take($ENV{OTHER})}",
        "if ($ENV{ROOT}) {delete $ENV{ROOT}; take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {unset(); take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {$ENV{ROOT}=undef; take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {my $v=1} take($ENV{ROOT})",
        "if ($ENV{ROOT} && unset()) {take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {if (rand()) {delete $ENV{ROOT}} take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {while (@ARGV) {take($ENV{ROOT}); delete $ENV{ROOT}}}",
        "if ($ENV{ROOT}) {local $ENV{ROOT}; take($ENV{ROOT})}",
        "if ($ENV{ROOT}) {my $v=\\$ENV{ROOT}; undef $$v; take($ENV{ROOT})}",
    ] {
        let r = report(body);
        assert!(
            r.issues()
                .iter()
                .any(|d| d.code == "TypeMismatch" && d.message.contains("of take")),
            "{body} {:?}",
            r.issues()
        );
    }
}

#[test]
fn cardinality_evidence_expires_on_alias_writes_and_unknown_emission_counts() {
    for body in [
        "my ($x,@a)=@_; push @a,1; return (@a,42)",
        "my ($x,@a)=@_; my @b=map {$_} @a; pop @b if $x;return (@b,42)",
        "my ($x,@a)=@_; my @b=map {$_} @a;my $p=\\@b;push @$p,2;return (@b,42)",
        "my ($x)=@_;my $p=$x;push @$p,1;my @b=@$x;return (@b,42)",
        "my (%p)=@_;$p{k}=[1];my @b=@{$p{k}||[]};return (@b,42)",
        "my ($x,@a)=@_;my @b=grep {$_} @a;return (@b,42)",
        "my ($x,@a)=@_;my @b=map {$_ ? (1,2) : ()} @a;return (@b,42)",
        "my ($x,@a)=@_; return (@a,42) if $x;return (@a,'bad')",
    ] {
        let r = check(&format!("sub f {{ {body} }}"));
        assert!(
            r.result_path_at(4).is_none(),
            "{body} {:?}",
            r.result_path_at(4)
        );
    }
    for args in [
        "$key=>[1]",
        "items=>[@ARGV]",
        "items=>[missing()]",
        "items=>missing()",
        "other=>missing()",
        "items=>[1],'odd'",
        "@ARGV",
    ] {
        let r = check(&format!(
            "sub f {{my (%p)=@_;my @v=@{{$p{{items}} || []}};return (@v,42)}} my ($x,$y)=f({args});"
        ));
        assert!(r.result_path_at(4).is_some());
        assert!(
            r.symbols()
                .iter()
                .filter(|s| s.declaration && matches!(s.name.as_str(), "$x" | "$y"))
                .all(|s| s.notation() != "Int"),
            "{args} {:?}",
            r.symbols()
        );
    }
}

#[test]
fn iterator_writes_revoke_argument_identity_and_check_element_storage() {
    for body in [
        r#"for (@x) { $_="bad" }"#,
        r#"for my $item (@x) { $item="bad"; last }"#,
        r#"$_="bad" for @x"#,
        r#"for my $item (@x) { $item="bad" if rand() }"#,
        r#"for (@x) { $_="bad"; return (@x,42) }"#,
        r#"my $p=\@x;for (@$p) { $_="bad" }"#,
    ] {
        let r = check(&format!(
            "sub f {{ my @x=@_;{body} return (@x,42) }} my ($result)=f(1);"
        ));
        let slot = r
            .symbols()
            .iter()
            .find(|s| s.name == "$result" && s.declaration)
            .unwrap();
        assert_ne!(slot.notation(), "Int", "{body}");
    }
    let r = check(r#"my @xs: Array<Int>=(1,2); for my $x (@xs) { $x='bad' }"#);
    assert!(
        r.issues().iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        r.issues()
    );
}

#[test]
fn writes_invalidate_the_selected_branch_values() {
    for change in [
        r"$x[0]=3",
        r"my $ptr=\@x; $ptr->[0]=3",
        r"for (@x) { $_=3 }",
    ] {
        let r = check(&format!(
            "sub f {{my ($flag,@rest)=@_; my @x=$flag ? ('a',1) : (); {change}; return (@x,@rest)}} my ($result)=f(1,'tag');"
        ));
        let result = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "$result")
            .unwrap();
        assert_ne!(result.notation(), "Str", "{change}");
    }
}

#[test]
fn grouped_declarations_and_last_indices_feed_the_same_collection_writes() {
    let r = check(
        r#"
    my (@list,%index);
    for my $item (@ARGV) {
        push @list, $item;
        $index{$item}=$#list;
    }
    my $positions=\%index;
    my $xs=\@list;
    my $direct=$#list;
    my $prefix=$#$xs;
    my $braces=$#{$xs};
    my $postfix=$xs->$#*;
    sub observed[IO](): ArrayRef<Int> { say 'read'; [1] }
    sub effect[Pure](): Int { $#{observed()} }
    "#,
    );
    for (name, ty) in [
        ("%index", "Hash<Int>"),
        ("$positions", "HashRef<Int>"),
        ("$direct", "Int"),
        ("$prefix", "Int"),
        ("$braces", "Int"),
        ("$postfix", "Int"),
    ] {
        let symbol = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(symbol.notation(), ty, "{name}");
    }
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].code.contains("Effect"), "{:?}", r.issues());
    let bad = check("my $txt='bad'; my $last=$#$txt;");
    assert!(
        bad.issues().iter().any(|d| d.code == "TypeMismatch"),
        "{:?}",
        bad.issues()
    );
}

#[test]
fn last_index_writes_invalidate_positions_and_argument_copies() {
    for resize in [
        r"$#x=-1",
        r"$#{\@x}=-1",
        r"my $ptr=\@x; $#$ptr=-1",
        r"my $ptr=\@x; $ptr->$#*--",
    ] {
        let r = check(&format!(
            "sub f {{ my @x=@_; {resize}; return (@x,'end') }} my ($got)=f(42);"
        ));
        let got = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == "$got")
            .unwrap();
        assert_ne!(got.notation(), "Int", "{resize}");
    }
    let r = check(r"my @a=(1,2); my $p=\@a; $#$p=-1; my $old=$a[1];");
    let old = r
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == "$old")
        .unwrap();
    assert_eq!(old.notation(), "Int | Undef");
}

#[test]
fn last_index_vivifies_only_writable_arrays() {
    let r = check(r#"my $x; my $copy=$x; my $end=$#$x; my $new=$x; my $old=$copy;"#);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$end", "Int"),
        ("$new", "ArrayRef<Never>"),
        ("$old", "Undef"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap();
        assert_eq!(s.notation(), ty);
    }
    assert!(
        check("my $x: Undef=undef; my $end=$#$x;")
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

#[test]
fn captured_prefix_rebases_only_an_untouched_callback_tail() {
    let header = "sub sink($label: Str, $n: Int, $key: Str): Int { $n } my $label='row';";
    let relay = format!("{header} my $f=sub {{ return sink($label,@_) }};");
    let good = check(&format!("{relay} $f->(2,'id');"));
    assert!(good.issues().is_empty(), "{:?}", good.issues());
    for (call, code) in [
        ("$f->(1);", "ArityMismatch"),
        ("$f->('bad','id');", "TypeMismatch"),
        ("$f->(1,2);", "TypeMismatch"),
    ] {
        let report = check(&format!("{relay} {call}"));
        assert!(report.issues().iter().any(|d| d.code == code), "{call}");
    }
    assert!(
        check(&format!("{header} my $f=sub {{ sink(1,@_) }};"))
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
    for value in [
        "sink(shift,@_)",
        "sink(@_,$label)",
        "shift; sink($label,@_)",
        "sink(@more,@_)",
    ] {
        let report = check(&format!("{header} my $f=sub {{ {value} }};"));
        assert!(
            report.issues().iter().any(|d| d.code == "Unchecked"),
            "{value}"
        );
    }
}

#[test]
fn newly_appended_values_bound_offsets_until_a_resize() {
    let r = check(
        r#"sub sizes { my ($s,@more)=@_;
        my @a; push @a,length("$s"); my $last=$a[-1]; my $prior=$a[-2];
        my $alias=\@a; pop @$alias; my $gone=$a[-1];
        my @b; unshift @b,1,2; my $second=$b[1];
        my @c; push @c, @more; my $maybe=$c[-1];
    }"#,
    );
    for (name, ty) in [
        ("$last", "Int"),
        ("$prior", "Int | Undef"),
        ("$gone", "Int | Undef"),
        ("$second", "Int"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(s.notation(), ty, "{name}");
    }
    assert!(
        check("sub tail(@args: Int) { my @a; push @a, @args;my $n: Int = $a[-1] }")
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

#[test]
fn last_index_vivifies_unconstrained_nested_slots_but_respects_declared_storage() {
    let good = check("my $groups=[[1]]; my $last=$#{$groups->[4]};");
    assert!(good.issues().is_empty(), "{:?}", good.issues());
    for src in [
        "my $groups: ArrayRef<Int>=[1];my $n=$#{$groups->[0]};",
        "my $groups=[1];my $n=$#{$groups->[0]};",
    ] {
        assert!(check(src).issues().iter().any(|d| d.code == "TypeMismatch"));
    }
}
