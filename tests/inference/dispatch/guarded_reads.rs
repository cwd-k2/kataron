use super::{analyze, inferred};

#[test]
fn narrow_only_the_surviving_edge() {
    for body in [
        "return 0 unless defined $r->{n}; $r->{n} * 2",
        "my $v=$r->{n}; return 0 if !defined $v; $v * 2",
        "return defined($r->{n}) ? $r->{n} * 2 : 0",
        "return !defined($r->{n}) ? 0 : $r->{n} * 2",
        "if (defined $r->{n}) {return $r->{n}*2} else {return 0}",
        "unless (defined $r->{n}) {return 0} return $r->{n}*2",
    ] {
        let r = analyze(&format!(
            r#"
            sub amount {{my $r=shift; {body}}}
            my $a=amount(+{{n=>undef}}); my $b=amount(+{{x=>2}});
            my $c=amount(+{{n=>0}}); my $d=amount(+{{n=>1.25}});
            amount(+{{n=>'bad'}});
        "#
        ));
        assert_eq!(r.issues().len(), 1, "{body}: {:?}", r.issues());
        assert_eq!(r.issues()[0].code, "TypeMismatch");
        for n in ["$a", "$b", "$c"] {
            inferred(&r, n, "Int")
        }
        inferred(&r, "$d", "Num");
    }
}

#[test]
fn delete_reinsert_and_explicit_undef_through_an_alias() {
    let r = analyze(
        r#"
        sub exists_read { my $r=shift; return 1 unless exists $r->{x}; $r->{x}*2 }
        sub defined_read { my $r=shift; return undef unless defined $r->{x}; $r->{x}*2 }
        my $o=+{x=>5}; my $alias=$o;
        my $first=exists_read($o);
        delete $alias->{x};
        my $second=exists_read($o);
        my $third=defined_read($o);
        $alias->{x}=undef;
        exists_read($o);
        my $fourth=defined_read($o);
        $o->{x}=4;
        my $last=defined_read($alias);
    "#,
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("exists_read.x"));
    for n in ["$first", "$second", "$last"] {
        inferred(&r, n, "Int")
    }
    for n in ["$third", "$fourth"] {
        inferred(&r, n, "Undef")
    }
}

#[test]
fn guard_order_and_key_identity() {
    let r = analyze(
        r#"
        sub amount {my ($r,$k)=@_; return 0 unless exists $r->{gate};
            return undef unless defined $r->{$k}; $r->{$k}*2}
        my $o=+{gate=>undef, price=>1.5, label=>'bad'};
        my $key='price';
        my $a=amount($o,$key);
        $key='label';
        amount($o,$key);
        my $b=amount(+{label=>'bad'},'label');
        my $c=amount($o,'other');
        my $d=amount($o,'gate');
    "#,
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("amount.label"));
    inferred(&r, "$a", "Num");
    inferred(&r, "$b", "Int");
    inferred(&r, "$c", "Undef");
    inferred(&r, "$d", "Undef");
}

#[test]
fn guards_cannot_reach_through_a_store_or_an_opaque_call() {
    for action in [
        "$r->{n}=2.5",
        "my $alias=$r; $alias->{n}=2.5",
        "unknown($r)",
    ] {
        let r = analyze(&format!(
            "sub calc {{ my $r=shift; return 0 unless defined $r->{{n}}; {action}; $r->{{n}}*2 }}
            my $out=calc(+{{n=>1}});"
        ));
        inferred(&r, "$out", "Num");
    }
}

#[test]
fn result_conversions_at_print_and_say_are_observations() {
    let r = analyze(
        r#"
        use v5.40;
        sub items { return [1] }
        sub output {my $x=shift; print $x}
        sub forward {my $x=shift; output($x)}
        print items(); say items(); forward(+{price=>1});
        my @items=(1,2); print @items; say 1; print "ok"; warn items();
    "#,
    );
    let uses: Vec<_> = r
        .issues()
        .iter()
        .filter(|d| d.message.contains("may stringify"))
        .collect();
    assert_eq!(uses.len(), 3, "{:?}", r.issues());
    assert!(uses.iter().all(|d| d.code == "Unchecked"));
    assert!(uses[1].message.starts_with("say "));
    assert!(uses[2].message.contains("price"));
    inferred(&r, "items", "[Pure]() -> ArrayRef<Int>");
}

#[test]
fn guarded_projections_keep_only_reachable_exits() {
    let r = analyze(
        r#"
        sub fetch {my $r=shift; return undef unless exists $r->{n}; $r->{n}}
        sub qty {my $r=shift; return 1 unless defined $r->{n}; return $r->{n}}
        my $n=fetch(+{n=>'txt'}); my $m=fetch(+{x=>3});
        my $a=qty(+{n=>undef}); my $b=qty(+{n=>1.5});
        my $row=+{n=>3}; my $s=$row;
        if(rand()){ delete $s->{n} }
        my $v=fetch($row);
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$n", "Str"),
        ("$m", "Undef"),
        ("$a", "Int"),
        ("$b", "Num"),
        ("$v", "Int | Undef"),
    ] {
        inferred(&r, name, ty);
    }
}

#[test]
fn optional_field_with_an_open_tail_preserves_undef() {
    let r = analyze(
        r#"
        use Kataron;
        sub cost { my $o=shift; return undef unless defined $o->{price}; $o->{price} * 3 }
        sub reader<r: Row>($x: +{ price?: Int | Undef, ..r }): Int | Undef { cost($x) }
        sub closed($x: +{ price?: Int | Undef }): Int | Undef { cost($x) }
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn a_conditional_rebinding_does_not_repair_every_reference() {
    let r = analyze(
        r#"
        sub get_n { my $r=shift; return undef unless exists $r->{n}; $r->{n} }
        sub twice { my $r=shift; return 0 unless defined $r->{n}; $r->{n} * 2 }
        my $r=+{n=>'bad',label=>'a'};
        my $s=$r;
        if (@ARGV) { $s=+{n=>1,label=>5} }
        my $copy=$s;
        $copy->{n}=4;
        my $possible=get_n($r);
        my $certain=get_n($s);
        my $label=$r->{label};
        twice($r);
        twice($s);
        delete $s->{n};
        my $removed=get_n($copy);
        my $old=get_n($r);
    "#,
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("twice.n"));
    inferred(&r, "$possible", "Int | Str");
    inferred(&r, "$certain", "Int");
    inferred(&r, "$label", "Str");
    inferred(&r, "$removed", "Undef");
    // The two successive weak stores do not track path correlations.
    inferred(&r, "$old", "Int | Str | Undef");
}

#[test]
fn a_selected_reference_can_write_either_input() {
    let src = r#"
        sub twice { my $r=shift; return 0 unless defined $r->{n}; $r->{n} * 2 }
        sub value_n { my $r=shift; return 0 unless exists $r->{n}; $r->{n} }
        my $a=+{n=>1}; my $b=+{n=>2};
        my $s=@ARGV ? $a : $b;
        $s->{n}=undef;
        my $left=value_n($a); my $right=value_n($b);
        my $selected=value_n($s);
        my $safe=twice($a);
        $s=+{n=>2}; $s->{n}='bad';
        my $unchanged=value_n($b);
    "#;
    let r = analyze(src);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for n in ["$left", "$right", "$unchanged"] {
        inferred(&r, n, "Int | Undef");
    }
    inferred(&r, "$selected", "Undef");
    inferred(&r, "$safe", "Int");
    let r = analyze(&src.replace("defined", "exists"));
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("twice.n"));
}

#[test]
fn nested_alias_update_keeps_sibling_fields_local() {
    let r = analyze(
        r#"
        my $r=+{child=>+{n=>1}, label=>2}; my $s=$r;
        if (@ARGV) { $s=+{child=>+{n=>2}, label=>'other'} }
        $s->{child}{n}='changed';
        my $x=$r->{child}{n}; my $y=$s->{child}{n}; my $z=$r->{label};
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$x", "Int | Str");
    inferred(&r, "$y", "Str");
    inferred(&r, "$z", "Int");
}

#[test]
fn joined_alias_cannot_bypass_a_declared_field_type() {
    let r = analyze(
        r#"
        my $r: +{n:Int}=+{n=>1};
        my $s=$r;
        if (@ARGV) { $s=+{n=>2} }
        $s->{n}=undef;
    "#,
    );
    assert!(
        r.issues()
            .iter()
            .any(|i| i.code == "TypeMismatch" && i.message.contains("element assignment")),
        "{:?}",
        r.issues()
    );
}

#[test]
fn selected_write_checks_all_contracts_in_either_order() {
    for (a, b) in [("Num", "Int"), ("Int", "Num")] {
        let src = format!(
            r#"
            my $r: +{{n:{a}}}=+{{n=>1}};
            my $t: +{{n:{b}}}=+{{n=>2}};
            my $s=@ARGV ? $r : $t;
        "#
        );
        for op in ["$s->{n}=1.5", "delete $s->{n}"] {
            let r = analyze(&format!("{src} {op};"));
            assert!(
                r.issues().iter().any(|i| i.code == "TypeMismatch"),
                "{op} {:?}",
                r.issues()
            );
        }
        let r = analyze(&format!("{src} $s->{{n}}=3;"));
        assert!(r.issues().is_empty(), "{:?}", r.issues());
    }
    let r = analyze("my $r: +{n?:Int}=+{n=>1}; my $a=$r; delete $a->{n};");
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}
