package KataronTest::Script;
use v5.40;
use Exporter 'import';
use Test::More;
use KataronTest::Process;
our @EXPORT = qw($dir $file $checker $magic run invoke runs);
use File::Temp qw(tempdir);
use File::Spec;
use Config;
use Kataron ();

our $dir = tempdir(CLEANUP => 1);
our $file = "$dir/script.pl";
our $magic = defined &Kataron::Magic::native;
our $checker = $ENV{KATARON_BIN} // File::Spec->rel2abs('../target/debug/kataron');

sub run ($src, @args) {
    return invoke($src, ["arg"], "stdin\n", @args);
}
sub invoke ($src, $argv, $input, @args) {
    open my $fh, '>:raw', $file or die $!;
    print {$fh} $src;
    close $fh or die $!;
    local $ENV{PERL5LIB} = join $Config{path_sep}, 'blib/lib', 'blib/arch', $dir;
    local $ENV{PATH} = '';
    local $ENV{KATARON_BIN} = $checker;
    return KataronTest::Process::run($input, $^X, @args, $file, @$argv);
}
sub runs ($src,$expected,$label) {
    local $Test::Builder::Level = $Test::Builder::Level + 1;
    my $result = run($src);
    is_deeply $result, [0,$expected,''], $label or diag explain $result;
}
1;
