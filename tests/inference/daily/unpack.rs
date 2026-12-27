use super::{analyze, types};
use std::process::Command;

#[test]
fn binary_fields_follow_length_checks_and_call_context() {
    let r = analyze(
        r#"
my ($one,$two)=unpack("vv","12");
my $short=unpack("V","12");
my ($smaller)=unpack("VC","X");
my $cmd=shift;
my $long=unpack("V",$cmd);
my $single=scalar unpack("CC","12");
my @all=unpack("C*","abc");
my @hex=unpack("(H2)*","abc");
sub guarded($data: Str): Int {die "short" if length $data < 6;return unpack("N",substr($data,2,4));}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$one", "Int"),
            ("$two", "Undef"),
            ("$short", "Undef"),
            ("$smaller", "Int"),
            ("$long", "Int | Undef"),
            ("$single", "Int"),
            ("@all", "Array<Int>"),
            ("@hex", "Array<Str>"),
        ],
    );
    let bad = analyze(
        r#"my $format = shift; my $input=shift // die;
my $dynamic=unpack($format,$input);
my $invalid=unpack("V","X")+1;
if (length $input >= 4) { $input = 'x'; my $n: Int = unpack("V",$input); }"#,
    );
    assert_eq!(
        bad.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unchecked", "TypeMismatch", "TypeMismatch"],
        "{:?}",
        bad.issues()
    );
}

#[test]
fn text_fields_shift_when_earlier_integers_are_truncated() {
    let r = analyze(
        r#"
my $data=shift // die;
my ($first,$second,$third)=unpack("N2a4", $data);
my $either=unpack("Na*", $data);
my ($a,$b,$c)=unpack("NCa4", "X");
my ($hex,$next)=unpack("H3C", "123");
my ($short,$gone)=unpack("Z4C","1234");
if (length $data >= 8) {
    my ($n,$tag,$tail)=unpack("Na4C",$data);
    $data="x";
    my $after=unpack("Na4C",$data);
}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$first", "Int | Str"),
            ("$second", "Int | Str | Undef"),
            ("$third", "Str | Undef"),
            ("$either", "Int | Str"),
            ("$a", "Int"),
            ("$b", "Str"),
            ("$c", "Undef"),
            ("$hex", "Str"),
            ("$next", "Int"),
            ("$short", "Str"),
            ("$gone", "Undef"),
            ("$n", "Int"),
            ("$tag", "Str"),
            ("$tail", "Int | Undef"),
            ("$after", "Int | Str"),
        ],
    );
    let unsupported = analyze(r#"my $x=unpack("C257a2", ""); my $y=unpack("a4C*", "");"#);
    assert_eq!(
        unsupported
            .issues()
            .iter()
            .filter(|d| d.code == "Unchecked")
            .count(),
        2
    );
}

#[test]
fn mixed_unpack_matches_perl_across_truncation_boundaries() {
    // Distinguish native numbers from strings even for numeric-looking hex.
    let formats = [
        "b9C",
        "B8C",
        "Na4",
        "Na4N",
        "N2Ca2",
        "A2nC",
        "vZ3C",
        "H3C",
        "a0V",
        "Na*",
        "H2a2n",
        "a8 Na4 N2 C5",
    ];
    let out=Command::new("perl").args(["-MB", "-e", r#"
        sub kind { !defined $_[0] ? 'Undef' : B::svref_2object(\$_[0])->FLAGS & B::SVp_IOK() ? 'Int' : 'Str' }
        for my $fmt (@ARGV) {
            for my $n (0..33) {
                my $v = "X" x $n;
                my @items = unpack($fmt, $v);
                my $scalar = unpack($fmt, $v);
                print join(" ", kind($scalar), map { kind($_) } @items), "\n";
            }
        }
    "#]).args(formats).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let want = String::from_utf8(out.stdout).unwrap();
    let mut cases = want.lines();
    for fmt in formats {
        for n in 0..=33 {
            let literal = "X".repeat(n);
            let expected: Vec<_> = cases.next().unwrap().split_whitespace().collect();
            let names: Vec<_> = (1..=expected.len()).map(|i| format!("$v{i}")).collect();
            let args = names.join(",");
            let r = analyze(&format!(
                "my $head=unpack('{fmt}','{literal}'); my ({args})=unpack('{fmt}','{literal}');"
            ));
            assert!(r.issues().is_empty(), "{fmt}/{n}: {:?}", r.issues());
            let actual: Vec<_> = r
                .symbols()
                .iter()
                .filter(|s| s.declaration)
                .map(|s| s.notation())
                .collect();
            let mut padded = expected;
            padded.push("Undef");
            assert_eq!(actual, padded, "{fmt} with {n} bytes");
        }
    }
}
