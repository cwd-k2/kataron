use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

{
    open my $sample, '<', '../tests/fixtures/daily/cost.pl' or die $!;
    local $checker = 'must-not-run';
    runs(do {local $/; <$sample>}, "700\n", 'typed daily script runs without a checker');
}
{
    local $checker = 'must-not-run';
    for my $case (
        [lines => ['../tests/fixtures/daily/in.tsv'], '', "2\n"],
        [sum => [], "a\t2\nb\tbogus\nbad\nc\t3\n", "5\n"],
        [count => [], '', "blue 1\nred 2\n"],
        [squares => [], '', "4,16\n"],
        [date => ['2025-08-14'], '', "2026-08-14\n"],
        [port => [], '', "8081\n"],
        [port => ['1234'], '', "1235\n"],
        [options => [], '', "11\n"],
        [options => ['--limit','21'], '', "22\n"],
        [config => [], '', "5\n"],
        [path => [], '', File::Spec->catfile('data','log.txt') . "\n"],
    ) {
        my ($name, $argv, $input, $output) = @$case;
        open my $sample, '<', "../example/daily/$name.pl" or die $!;
        my $src = do {local $/; <$sample>};
        is_deeply invoke($src, $argv, $input), [0,$output,''], "typed $name with @$argv";
    }
}
done_testing;
