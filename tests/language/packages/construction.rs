use super::{analyze, has_issue, inferred};

#[test]
fn attribute_producers_must_establish_the_storage_contract() {
    for producer in [
        "default => 'bad'",
        "default => sub { 'bad' }",
        "lazy => 1, default => sub { 'bad' }",
        "builder => 'build_n'",
    ] {
        let src = format!(
            r#"
            package Item {{
                use Mouse;
                def __PACKAGE__: Type {{ n: Int }}
                has n => (is => 'ro', {producer});
                sub build_n($self): Str {{ 'bad' }}
            }}
            my $n = Item->new->n;
        "#
        );
        has_issue(&src, "TypeMismatch");
        inferred(
            &analyze(&src.replace("'bad'", "42").replace(": Str", ": Int")),
            &[("$n", "Int")],
        );
    }
}

#[test]
fn native_required_is_independent_of_initialized() {
    let source = r#"
        class Meter {
            def __PACKAGE__: Type { n: Int }
            field $n :reader :param;
        }
        my $n = Meter->new()->n;
    "#;
    has_issue(source, "MissingField");
    inferred(
        &analyze(&source.replace("new()", "new(n => 1)")),
        &[("$n", "Int")],
    );
    let uninitialized = source.replace(" :param", "");
    has_issue(&uninitialized, "UninitializedField");
    for init in [" = 1;", "; ADJUST { $n = 1 }"] {
        inferred(
            &analyze(&uninitialized.replace(":reader;", &format!(":reader{init}"))),
            &[("$n", "Int")],
        );
    }
    has_issue(
        &uninitialized.replace(":reader;", ":reader; ADJUST { $n = 1 if rand() }"),
        "UninitializedField",
    );
}

#[test]
fn construction_hooks_establish_presence_only_for_their_own_storage() {
    let mouse = r#"
      package Counter {
        use Mouse;
        def __PACKAGE__: Type { n: Int }
        has n => (is=>'ro',init_arg=>undef);
        sub BUILD($self,$args) { $self->{n} = 1; }
      }
      my $n=Counter->new->n;
    "#;
    inferred(&analyze(mouse), &[("$n", "Int")]);
    has_issue(&mouse.replace("= 1", "= 'oops'"), "TypeMismatch");
    has_issue(
        &mouse.replace("$self->{n} = 1", "$args->{n} = 1"),
        "UninitializedField",
    );
    let native = "class Meter; field $n: Int :reader; ADJUST { $n = 1 }";
    inferred(&analyze(native), &[]);
    has_issue(
        &native.replace("$n = 1", "my $n = 1; $n = 2"),
        "UninitializedField",
    );
}

#[test]
fn generated_writes_and_lazy_reads_are_not_pure() {
    let src = r#"
        package Item {
            use Mouse;
            has n => (is=>'rw',isa=>'Int',lazy=>1,default=>sub {42});
        }
        sub read[Pure]($i:Item): Int { $i->n }
    "#;
    has_issue(src, "EffectMismatch");
    has_issue(
        &src.replace("$i->n }", "$i->n(1) }").replace("lazy=>1,", ""),
        "EffectMismatch",
    );
}

#[test]
fn all_normal_exits_must_establish_the_field() {
    let native = |body: &str| format!("class Meter; field $n: Int :reader; ADJUST {{ {body} }}");
    for body in [
        "if (rand()) {if (rand()) {die 'x'} else {$n=1}} elsif(rand()) {$n=2} else {$n=3}",
        "if (rand()) {my $n=1} $n=2",
        "while (rand()) {last if rand(); $n=1} $n=2",
        "{my $n=1} $n=2",
        "die 'x' unless rand(); $n=2",
    ] {
        let r = analyze(&native(body));
        assert!(
            !r.issues().iter().any(|d| d.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "while (rand()) {$n=1}",
        "if (rand()) {$n=1} elsif (rand()) {$n=2}",
        "if (rand()) {my $n=1} else {$n=2}",
        "$n=1; undef $n",
        "$n=1; while (rand()) {undef $n; last}",
        "my $r=\\$n; $$r=1",
        "my $r=\\$n; $n=1; undef $$r",
        "my $r=\\$n; my $s=$r; $n=1; unknown($s)",
    ] {
        has_issue(&native(body), "UninitializedField");
    }
    let wrong = native("if(rand()) {$n=1} else {$n='bad'}");
    has_issue(&wrong, "TypeMismatch");
    assert!(
        !analyze(&wrong)
            .issues()
            .iter()
            .any(|d| d.code == "UninitializedField")
    );
}

#[test]
fn construction_tracks_aliases_and_returns() {
    let build = |body: &str| {
        format!(
            "package Meter {{ use Mouse; def __PACKAGE__: Type {{ n: Int }} has n => (is=>'ro',init_arg=>undef); sub BUILD($self,$args) {{ {body} }} }}"
        )
    };
    for body in [
        "my $s=$self; $s->{n}=1",
        "for my $slot ($self->{n}) { $slot=1 }",
        "for ($self->{n}) { $_=1 }",
        "$_=1 for $self->{n}",
        "$self->{n}=1; for my $slot ($self->{n}) {my $slot=0}",
        "if (rand()) {$self->{n}=2; return} $self->{n}=1",
        "die 'x' if rand(); $self->{n}=1",
        "my $s=$self; $self=$args; $s->{n}=2",
        "{my $self=$args} $self->{n}=1",
    ] {
        let r = analyze(&build(body));
        assert!(
            !r.issues().iter().any(|d| d.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "return if rand(); $self->{n}=1",
        "for my $slot ($self->{n}) { next if rand(); $slot=1 }",
        "for my $slot ($self->{n}) { my $slot=1 }",
        "$self->{n}=1; for ($self->{n}) {undef $_}",
        "for my $slot ($self->{n}) { return if rand(); $slot=1 }",
        "{ $self=$args; my $self=1 } $self->{n}=1",
        "while(rand()) {return} $self->{n}=1",
        "my $s=$self; $s=$args if rand(); $s->{n}=1",
        "my $s=$self; $s->{n}=1; delete $self->{n}",
        "$self->{n}=1; my $s=$self; delete $s->{n}",
        "$self->{n}=1; unknown($self)",
        "$self{n}=1",
        "my $r=\\$self->{n}; $self->{n}=1; undef $$r",
    ] {
        has_issue(&build(body), "UninitializedField");
    }
    has_issue(&build("my $s=$self; $s->{n}='bad'"), "TypeMismatch");
    has_issue(
        &build("for my $slot ($self->{n}) { $slot='bad' }"),
        "TypeMismatch",
    );
}

#[test]
fn construction_binds_the_original_perl_argument_slot() {
    for framework in ["Mouse", "Moo"] {
        let build = |body: &str| {
            format!(
                "package Meter {{ use {framework}; def __PACKAGE__: Type {{ n: Int }} has n => (is=>'ro',init_arg=>undef); sub BUILD {body} }}"
            )
        };
        for setup in [
            "{my $obj=shift;",
            "{my ($obj,$args)=@_;",
            "($obj,$args) {",
            "{my $obj=shift @_;",
        ] {
            let ok = build(&format!("{setup} $obj->{{n}}=1 }}"));
            let report = analyze(&ok);
            assert!(report.issues().is_empty(), "{ok}: {:?}", report.issues());
            let invalid = analyze(&ok.replace("=1 }", "='bad' }"));
            assert!(
                invalid.issues().iter().any(|d| d.code == "TypeMismatch"),
                "{ok}: {:?}",
                invalid.issues()
            );
            assert!(
                !invalid
                    .issues()
                    .iter()
                    .any(|d| d.code == "UninitializedField")
            );
        }
        for body in [
            "{my (undef,$obj)=@_; $obj->{n}=1}",
            "{my $first=shift; my $obj=shift; $obj->{n}=1}",
            "{my ($obj,$args)=@_; $obj=$args; $obj->{n}=1}",
            "{my ($obj,$args)=@_; {my ($tmp,$obj)=@_; $obj->{n}=1}}",
            "{my $obj=shift @other; $obj->{n}=1}",
            "{my ($obj,$args)=@_; return if rand(); $obj->{n}=1}",
        ] {
            has_issue(&build(body), "UninitializedField");
        }
    }
    has_issue(
        "class Meter; field $n: Int :reader; ADJUST { my ($x,$n)=(1,2); $n=3 }",
        "UninitializedField",
    );
}

#[test]
fn construction_intersects_only_reachable_loop_exits() {
    let native = |body: &str| format!("class Meter; field $n: Int :reader; ADJUST {{ {body} }}");
    for body in [
        "for my $slot ($n) { $slot=1 }",
        "do { $n=1 } while 0",
        "while (1) {$n=1; last}",
        "for (;;) { if (rand()) {die 'no'} $n=1; last }",
        "for (1) {next} continue {$n=1}",
        "for (1) {$n=2; last} continue {undef $n}",
        "for (qw(a b)) { $n=1; redo if rand(); last }",
        "$n=1; for my $n (1) {undef $n}",
        "$n=1; while (0) { undef $n }",
        "$n=1; for (my $n=0; $n<2; ++$n) {undef $n}",
        "OUT: while (1) {while (1) { $n=1; last OUT }}",
        "for ($n=1; 0; ) { undef $n }",
    ] {
        let r = analyze(&native(body));
        assert!(
            !r.issues().iter().any(|i| i.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "for my $slot ($n) { next; $slot=1 }",
        "$n=1; for my $slot ($n) { undef $slot }",
        "{ last; $n=1 }",
        "do { undef $n } until 1",
        "while (rand()) { $n=1; last }",
        "while (1) {last if rand(); $n=1; last}",
        "for (1) {next if rand(); $n=1}",
        "for (1) { $n=1 } continue { undef $n }",
        "for my $x (@unknown) {$n=1}",
        "OUT: while (1) { while (1) { last OUT } $n=1 }",
        "for (1) { my $n=1 }",
    ] {
        has_issue(&native(body), "UninitializedField");
    }
    has_issue(&native("for my $slot ($n) { $slot='bad' }"), "TypeMismatch");
    has_issue(
        &native("for (1) {next} continue {$n='bad'}"),
        "TypeMismatch",
    );
}

#[test]
fn parallel_copies_preserve_receiver_and_reference_identity() {
    let build = |body: &str| {
        format!(
            "package Item {{use Mouse; def __PACKAGE__: Type {{n:Int}} has n=>(is=>'ro',init_arg=>undef); sub BUILD($self,$args) {{ {body} }} }}"
        )
    };
    for body in [
        "my ($s)=($self); $s->{n}=1",
        "my (undef,$s)=($args,$self); $s->{n}=1",
        "my (undef,$s)=([],$self); $s->{n}=1",
        "my (undef,$s)=(+{a=>1},$self); $s->{n}=1",
        "my $s=(($self)); $s->{n}=1",
        "my ($a,$b)=($self,$args); ($a,$b)=($b,$a); $b->{n}=1",
        "my ($other,$self)=($self,$args); $other->{n}=1",
    ] {
        let r = analyze(&build(body));
        assert!(
            !r.issues().iter().any(|d| d.code == "UninitializedField"),
            "{body}: {:?}",
            r.issues()
        );
    }
    for body in [
        "$self->{n}=1; my ($s)=($self); delete $s->{n}",
        "$self->{n}=1; my ($s)=(@args,$self); delete $s->{n}",
        "$self->{n}=1; my ($a,$b)=($self,$args); ($a,$b)=($b,$a); delete $b->{n}",
        "my ($a,$b)=($self,$args); ($a,$b)=($b,$a); $a->{n}=1",
        "my ($ref)=(\\$self->{n}); $self->{n}=1; undef $$ref",
        "my ($a,$b)=(@args,$self); $b->{n}=1",
        "my ($a,$b)=($self,$self=$args); $a->{n}=1",
        "$self->{n}=1; my $s=rand() ? $self : $args; delete $s->{n}",
    ] {
        has_issue(&build(body), "UninitializedField");
    }
    let r = analyze(&build("my ($s)=($self); $s->{n}='bad'"));
    assert!(r.issues().iter().any(|d| d.code == "TypeMismatch"));
    assert!(!r.issues().iter().any(|d| d.code == "UninitializedField"));
}
