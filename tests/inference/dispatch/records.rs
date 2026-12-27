use super::{analyze, inferred};

#[test]
fn record_arithmetic_specializes_each_plain_call() {
    let r = analyze(
        r#"
        sub total { my $r=shift; my $alias=$r; my $p=$alias->{cents}; $p * ($alias->{units} // 1) }
        sub units { my ($r)=@_; $r->{units} // 1 }
        sub half { $_[0]->{cents} / 2 }
        my $o = +{cents=>4}; my $copy = $o;
        my $a = total($copy);
        my $b = total(+{cents=>4, units=>1.5});
        my $c = total(+{cents=>4, units=>undef});
        my $d = units($o);
        my $e = units(+{units=>'some'});
        my $f = half($o);
        my $g = total(+{cents=>'003'});
        my $h = total(+{cents=>4,units=>0});
        my $digits = '003';
        my $j = total(+{cents=>$digits});
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, ty) in [
        ("$a", "Int"),
        ("$b", "Num"),
        ("$c", "Int"),
        ("$d", "Int"),
        ("$e", "Str"),
        ("$f", "Num"),
        ("$g", "Num"),
        ("$h", "Int"),
        ("$j", "Num"),
    ] {
        inferred(&r, name, ty);
    }
}

#[test]
fn plain_record_errors_reach_calls_without_rewriting_the_callee() {
    for body in [
        "my $x=shift; $x->{cost}*2",
        "my ($x)=@_; $x->{cost}*2",
        "$_[0]->{cost}*2",
        "my $r=shift; my $x=$r->{cost}; return $x*2",
    ] {
        let r = analyze(&format!(
            "sub price {{ {body} }}
          price(+{{wrong=>1}}); price(+{{cost=>undef}}); price(+{{cost=>'bad'}});
          my $ok = price(+{{cost=>2}});"
        ));
        let codes: Vec<_> = r.issues().iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            ["MissingField", "TypeMismatch", "TypeMismatch"],
            "{body}: {:?}",
            r.issues()
        );
        assert!(r.issues().iter().all(|d| d.message.contains("cost")));
        inferred(&r, "$ok", "Int");
    }
}

#[test]
fn readonly_record_call_does_not_relax_shared_writable_storage() {
    let pre = r#"
        use Kataron;
        def Order: Type = +{ cents: Int, units?: Int };
        my $full = +{cents=>4, units=>2};
        my $short = +{cents=>4};
        my $copy = $short;
    "#;
    let r = analyze(&format!(
        "{pre}
        sub total[Pure]($o: Order): Int {{ $o->{{cents}} * ($o->{{units}} // 1) }}
        total($full); total($short); total($copy);
        my $bad=+{{cents=>4, units=>'bad'}}; total($bad);"
    ));
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
    for (result, body) in [
        ("Int", "$o->{units}=1; $o->{cents}"),
        ("Int", "my $a=$o; $a->{units}=1; $o->{cents}"),
        ("Order", "$o"),
    ] {
        let r = analyze(&format!(
            "{pre} sub action($o: Order): {result} {{ {body} }} action($full);"
        ));
        assert!(
            r.issues()
                .iter()
                .any(|d| d.code == "TypeMismatch" && d.message.contains("argument 1 of action")),
            "{body}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn record_reads_respect_rebinding_writes_and_hidden_fields() {
    let r = analyze(
        r#"
        sub total { my $r=shift; $r->{price} * 2 }
        sub update { my $r=shift; $r->{price}=2.5 }
        my $o = +{price=>5}; my $a = $o;
        $a = +{price=>2.5};
        my $old = total($o);
        my $new = total($a);
        my $s = $o;
        update($s);
        my $later = total($o);
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    inferred(&r, "$old", "Int");
    inferred(&r, "$new", "Num");
    inferred(&r, "$later", "Num");
    let r = analyze(
        r#"
        use Kataron;
        sub read_units($o: +{ cents: Int, units?: Int }): Int { $o->{units} // 1 }
        sub hidden($o: +{ cents: Int }): Int { read_units($o) }
    "#,
    );
    assert!(
        r.issues()
            .iter()
            .any(|d| d.code == "Unchecked" && d.message.contains("read_units")),
        "{:?}",
        r.issues()
    );
}

#[test]
fn record_key_arguments_are_resolved_per_call() {
    let r = analyze(
        r#"
        sub twice { my ($r, $key)=@_; $r->{$key} * 2 }
        my $o = +{cents=>4, rate=>1.5, label=>'bad'};
        my $a = twice($o, "cents");
        my $b = twice($o, 'rate');
        twice($o, 'label');
        twice($o, 'missing');
        my $c = twice($o, lc "CENTS");
    "#,
    );
    let codes: Vec<_> = r.issues().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["TypeMismatch", "MissingField"], "{:?}", r.issues());
    inferred(&r, "$a", "Int");
    inferred(&r, "$b", "Num");
    inferred(&r, "$c", "Num");
}
