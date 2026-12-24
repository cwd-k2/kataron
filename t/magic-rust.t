use v5.40;
use Test::More;
BEGIN {
    $ENV{KATARON_CHECK_BIN} //= 'target/debug/kataron-check';
    plan skip_all => 'build kataron-check for the CHECK integration test'
        unless -x $ENV{KATARON_CHECK_BIN};
}
use Kataron -check, -runtime;

type Count = Int;
sub wider :T(Count -> Num) ($x) { $x }
sub width :T(Str -> Int) ($s) { return length $s }
sub present :T(Str -> Bool) ($s) { defined $s }
sub above :T(Int -> Bool) ($n) { $n > 3 }
sub earlier :T(Int, Int -> Bool) ($x,$y) { $y < $x }
sub equal :T(Str, Str -> Bool) ($x,$y) { $x eq $y }
sub total :T(Int, Int -> Num) ($x,$y) { $x + $y }
sub invert :T(Bool -> Bool) ($x) { !$x }
sub bounded :T(Int -> Int) ($x) { $x + 1 }
sub computed :T(Int -> Num) ($n) { my $x = $n + 1; $x }
sub ordinary :T(Int -> Bool) ($n = 42) { $n > 0 }

BEGIN {
    is Kataron::Magic::elision(\&width), undef, 'no proof during compilation';
    is width('abc'), 3;
}
CHECK {
    # This CHECK runs before the checker registered at import.
    for my $shape ('Bool Int : p0 i4 gt', 'Bool Int : p0 i3 lt',
                   'Bool Num : p0 i3 gt', 'Bool Int : p1 i3 gt') {
        ok !Kataron::Magic::_apply_proof(\&above, 'main::above', $shape), "reject $shape";
    }
    ok !Kataron::Magic::_apply_proof(\&above, 'main::other', 'Bool Int : p0 i3 gt');
    require Kataron::RuntimeProof;
    my $runtime = { (__FILE__) => 1 };
    my $first = {function => 'main::above', file => 'elsewhere.pl', shape => 'Bool Int : p0 i3 gt'};
    my $batch = {version => 2, functions => [$first]};
    Kataron::RuntimeProof::install(JSON::PP::encode_json($batch), $runtime);
    is Kataron::Magic::elision(\&above), undef, 'the same name in another source is insufficient';

    $first->{file} = Cwd::abs_path(__FILE__);
    push $batch->{functions}->@*, { %$first, pads => [{name => '$x'}] };
    eval { Kataron::RuntimeProof::install(JSON::PP::encode_json($batch), $runtime) };
    like $@, qr/malformed pad proof/, 'incomplete later record rejects the response';
    is Kataron::Magic::elision(\&above), undef, 'earlier CV untouched on malformed response';
}
for my $cv (\&wider, \&width, \&present, \&above, \&earlier, \&equal, \&total, \&invert) {
    is Kataron::Magic::elision($cv), 'rust', 'CHECK matched the installed CV';
}
for my $cv (\&bounded, \&computed, \&ordinary) {
    is Kataron::Magic::elision($cv), undef, 'other bodies keep validation';
}
is wider(2), 2;
is_deeply [width('hello')], [5];
ok !above(3);
ok earlier(3,2);
ok equal('x','x');
is total(3,4), 7;
ok invert(!!0);
eval q{ width([]) };
like $@, qr/argument 1 expected Str/, 'entry still checked after CHECK';
ok !Kataron::Magic::_apply_proof(\&bounded, 'main::bounded', 'Int Int : p0 i1 add'),
    'no installation during RUN';
done_testing;
