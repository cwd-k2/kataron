use v5.40;
use Test::More;
use JSON::PP qw(decode_json);
use Typist -runtime;
use Typist::Syntax ();
open my $fh, '<', 't/fixtures/types.json' or die $!;
my $cases = decode_json(do { local $/; <$fh> });
for my $kind (sort keys %$cases) {
    for my $text ($cases->{$kind}->@*) {
        my $ok = eval {
            if ($kind =~ /signatures/) { Typist::Syntax::signature({}, $text) }
            else { Typist::Syntax::value({}, $text) }
            1;
        };
        ok($kind =~ /^bad/ ? !$ok : $ok, "$kind $text") or diag $@;
    }
}
BEGIN {
    type Row => '{id: Int, label?: Str?}';
    type Rows => '[Row]';
}
sub rows :T(Rows -> Rows) ($xs) { $xs }
sub scores :T({[Int]} -> Int) ($table) { 1 }
sub apply :T(<A, B> A, (A -> B) -> B) ($x, $f) { $f->($x) }
is_deeply rows([{id=>2}, {id=>1, label=>undef}]), [{id=>2}, {id=>1, label=>undef}];
is scores({a=>[1,2]}), 1;
is apply(2, sub ($n) { $n + 1 }), 3;
for my $bad (sub { rows([{}]) }, sub { scores({a=>['bad']}) }, sub { apply(1, 'bad') }) {
    eval { $bad->() };
    like $@, qr/argument \d expected/;
}
my $x :T((Str | Int)?) = undef;
$x = 'ok';
eval { $x = [] };
like $@, qr/assignment/;
is $x, 'ok';
done_testing;
