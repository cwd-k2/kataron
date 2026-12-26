use v5.40;
use Test::More;
use Config;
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

# The same absolute file is read by all entry points. Include one function
# requiring portable checks even when native dispatch is available.
open my $frames, '<', 't/fixtures/frames.pl' or die $!;
my $program = do { local $/; <$frames> };
my $plain = run($program);
is_deeply $plain, [0, "main::identity\n$file\n6\n1\n1\n4\nmain::delegating\n"
    . ("V\nS\n42\nL\n42\n" x 2) . "1\n2\n5\n1\n2\n1,2\nchanged/changed 2\n", ''], 'original Perl frames and contexts';
{
    local $ENV{PERL5LIB} = join $Config{path_sep}, 'blib/lib', 'blib/arch';
    for my $flags ([], $magic ? (['--native']) : ()) {
        my $actual = KataronTest::Process::run('', $checker, 'run', @$flags, $file);
        is_deeply $actual, $plain, "CLI preserves frames and contexts (@$flags)";
    }
}
is_deeply run($program =~ s/use Kataron;/use Kataron qw(:runtime);/r),
    $plain, 'import filter preserves frames and contexts';

my $rest = <<'PL';
use v5.40;
use Kataron;
sub count_items(@items: Int): Int { scalar @items }
say count_items();
say count_items(1, 2, 3);
eval { say count_items(1, 2, 'bad') };
say "rejected" if $@ =~ /argument \@items expected Int/;
PL
runs $rest, "0\n3\n3\n", 'ordinary execution leaves a slurpy parameter unchecked';
runs $rest =~ s/use Kataron;/use Kataron qw(:runtime);/r,
    "0\n3\nrejected\n", 'runtime checks every argument, including later slurpy elements';
done_testing;
