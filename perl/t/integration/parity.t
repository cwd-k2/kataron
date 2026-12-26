use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

plan skip_all => 'requires compiler' unless -x $checker;
open my $fh, '<', 't/fixtures/parity.pl' or die $!;
my $src = do { local $/; <$fh> };
my $expected = "42,3,7,a,6\nanswer\n12,-2\n" . ("rejected\n" x 4) . "1\n";
for my $disabled (0, 1) {
    local $ENV{KATARON_NO_ELISION} = $disabled;
    runs $src, $expected, "value and rejection parity with no-elision=$disabled";
    next unless $magic;
    runs $src.<<'PL', $expected . ($disabled ? "none,none\n0\n" : "parameter,rust\n1\n"), 'observe both proof paths';
say join ',', map { Kataron::Magic::elision($_) // 'none' } (\&exact, \&width);
say scalar @{Kataron::Magic::pads(\&scaled)};
PL
}
done_testing;
