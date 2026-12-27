use super::{codes, inferred, report};

#[test]
fn implicit_argument_tails_and_list_producers() {
    let r = report(
        r#"
        sub config { my ($self, %opts) = @_; $self->{tag} = 1; delete $self->{old}; $self->{name} = $opts{name}; }
        sub unpacked { my $class = shift; my ($k,$value) = @_; $value->{id} }
        sub direct { my %args = @_; $args{flag} }
        my ($key, $row) = external(); my $id = $row->{id};
        my ($one, $missing) = (1);
        my $count = (my @list = (1,2)); my $matches = grep { $_ } @list;
    "#,
    );
    for (name, expected) in [
        ("%opts", "Hash<Unchecked>"),
        ("%args", "Hash<Unchecked>"),
        ("$value", "Unchecked"),
        ("$row", "Unchecked"),
        ("$missing", "Undef"),
        ("$count", "Int"),
        ("$matches", "Int"),
    ] {
        assert_eq!(inferred(&r, name), expected, "{name}");
    }
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].message, "unresolved call to external");
}

#[test]
fn aggregate_writes_respect_sigils_and_declared_shapes() {
    let r = report(
        r#"
        my $item=42; my %item: Hash<Int> = (); my @item: Array<Int> = (1);
        $item{$row->{key}} = 'bad'; $item[0] = 'bad'; delete $item{unused};
        my $same = $item; my $field = $item{foo};
        my $r = +{a => 1}; my $alias = $r; $alias->{b} = "new"; my $b = $r->{b};
        my $closed: +{a: Int} = +{a=>1}; $closed->{b} = 1;
        my $typo = $r->{missing};
    "#,
    );
    assert_eq!(inferred(&r, "$same"), "Int");
    assert_eq!(inferred(&r, "$field"), "Int | Undef");
    assert_eq!(inferred(&r, "$b"), "Str");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        [
            "TypeMismatch",
            "TypeMismatch",
            "UnknownField",
            "UnknownField"
        ],
        "{:?}",
        r.issues()
    );
}

#[test]
fn joined_arrays_are_indexed_in_each_branch() {
    let r = report(
        "my @items=(1); if ($flag) { push @items, 's' } my $first=$items[0]; my $last=$items[-1]; my $maybe=$items[1];",
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$first"), "Int");
    assert_eq!(inferred(&r, "$last"), "Int | Str");
    assert_eq!(inferred(&r, "$maybe"), "Str | Undef");
}

#[test]
fn perl_context_and_destructive_lists() {
    let r = report(
        r#"
        my %a=(x=>1,y=>'str');
        my ($i,$s)=@a{qw(x y)};
        my $r=+{x=>1,y=>'str'};
        my ($x,$y)=@{$r}{qw(x y)};
        my @v=(1,'str');
        my $one=shift @v; my $two=pop @v; my $empty=pop @v;
        my $count=keys %a; my @k=keys %a;
        my $parts=split /-/, 'a-b'; my @words=split /-/, 'a-b';
        my ($sec,$min)=gmtime(100); my $date=localtime(100);
        my %out; @out{qw(left right)}=(1,'two');
        my $amount=(@v=(1,2));
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in [
        "$i", "$x", "$one", "$count", "$parts", "$sec", "$min", "$amount",
    ] {
        assert_eq!(inferred(&r, name), "Int", "{name}");
    }
    for name in ["$s", "$y", "$two", "$date"] {
        assert_eq!(inferred(&r, name), "Str");
    }
    for name in ["@k", "@words"] {
        assert_eq!(inferred(&r, name), "Array<Str>");
    }
    assert_eq!(inferred(&r, "$empty"), "Undef");
}

#[test]
fn inferred_storage_and_explicit_bounds() {
    let r = report(
        r#"
        my $f; $f->{a}{x}=1; $f->{a}{y}='ok';
        my $seen=$f->{a}{x}; my $other=$f->{a}{y};
        my @list=(); $list[0]=1; $list[1]='ok'; my $last=$list[-1];
        my $ref=[]; my $alias=$ref; $alias->[0]=7; my $after=$ref;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$seen"), "Int");
    assert_eq!(inferred(&r, "$other"), "Str");
    assert_eq!(inferred(&r, "$last"), "Str");
    assert_eq!(inferred(&r, "$after"), "ArrayRef<Int>");
    for s in [
        "my $p: TupleRef<Int, Str> = [1,'x']; pop @$p;",
        "my $p: ArrayRef<Int> = [1]; my $alias=$p; $alias->[0]='x';",
        "my %a: Hash<Int> = (x=>1); @a{qw(x)}=('bad');",
        "my $p: +{nested: +{n: Int}} = +{nested=>+{n=>1}}; $p->{nested}{n}='bad';",
        "my $p: Undef = undef; $p->{key}=1;",
        "my @x=(1,2); my $v=$x['bad'];",
    ] {
        assert!(codes(s).contains(&"TypeMismatch"), "{s} {:?}", codes(s));
    }
}

#[test]
fn initializers_and_wantarray_have_separate_contexts() {
    let r = report(
        r#"
        my $v; BEGIN { if($^O eq 'x'){$v=1}else{$v=2} }
        my $a=$v;
        sub choose {return 42 unless wantarray; ('left', 'right');}
        my $n=choose(); my ($left,$right)=choose();
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["$n", "$a"] {
        assert_eq!(inferred(&r, name), "Int");
    }
    for name in ["$left", "$right"] {
        assert_eq!(inferred(&r, name), "Str");
    }
}

#[test]
fn equality_does_not_force_object_parameters_to_numbers() {
    let r = report(
        r#"
        sub check_identity {
            my ($self,$other)=@_;
            my $id=$self->{id};
            return $self==$other;
        }
        my $item=+{position=>undef,weight=>0};
        $item->{position}=5; $item->{weight}=1.5;
        my $position=$item->{position}; my $score=$item->{weight};
        my $same=$item==$item;
    "#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(inferred(&r, "$position"), "Int");
    assert_eq!(inferred(&r, "$score"), "Num");
    assert_eq!(inferred(&r, "$same"), "Bool");
    assert!(codes("my $a: +{n:Int} = +{n=>0}; $a->{n}=1.5;").contains(&"TypeMismatch"));
    assert!(codes("my $r = +{}; my $n = $r + 1;").contains(&"TypeMismatch"));
}

#[test]
fn scalar_and_list_consumers_project_each_return_path() {
    let r = report(
        r#"
        sub items { my @xs=(1,2); return @xs; }
        my $n=items(); my ($a,$b)=items();
        sub absent {return ()}
        my $empty=absent();
        my @clock=Time::HiRes::gettimeofday();
        my $micros=$clock[1];
        my $seconds=Time::HiRes::gettimeofday();
        my $count=map { $_=>1 } qw(a b);
        my $bad=$count->{a};
    "#,
    );
    for key in ["$n", "$a", "$b", "$micros", "$count"] {
        assert_eq!(inferred(&r, key), "Int", "{key} {:?}", r.issues());
    }
    assert_eq!(inferred(&r, "$empty"), "Undef");
    assert_eq!(inferred(&r, "$seconds"), "Num");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn universal_can_keeps_a_known_method_signature_and_local_overrides() {
    let r = report(
        r#"
        package Field;
        sub read_value($self: Str,$index: Int): Str {"ok"}
        my $reader=Field->can('read_value');
        if($reader){my $value=$reader->('Field',2); my $bad=$reader->('Field','no');}
        package Override;
        sub can($self: Str,$name: Str): Int {1}
        my $own=Override->can('x');
    "#,
    );
    assert!(inferred(&r, "$reader").contains("Undef"));
    assert_eq!(inferred(&r, "$value"), "Str", "{:?}", r.issues());
    assert_eq!(inferred(&r, "$own"), "Int");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
}
