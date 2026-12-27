# Replay the repository's plain-Perl edits in PSC. Use the changed file as
# the entry point so extensionless scripts are also checked. No project runs.
use v5.40;
use File::Temp;
use FindBin;
use lib "$FindBin::Bin/../lib", "$FindBin::Bin/../../perl/t/lib";
use Kataron::Dev::Corpus::Source qw(dataset extract replace_once);
use Kataron::Dev::IO qw(read_file write_file);
use KataronTest::Process ();

my ($psc) = @ARGV;
die "usage: $0 PSC\n" unless @ARGV == 1;
my @flags = qw(--strict --warn-lossy-coercion --warn-possible-mismatch --warn-possible-undef);
my @include = map { "-I$_" } grep { m{^/usr/} && -d } @INC;
sub diagnostics ($root, $file) {
    my ($status, $out, $err) = @{KataronTest::Process::run(
        '', $psc, 'check', @flags, "-I$root/lib", @include, $file
    )};
    my @lines = grep { /:\d+:\d+: (warning|error): / } split /\n/, "$out$err";
    die "$status $out$err" if $status != 0 && ($status != 256 || !@lines);
    return [grep { s{^\Q$root/\E}{} } @lines];
}

say join "\t", qw(module edit new_diagnostics);
for my $case (dataset('projects')->@*) {
    my $root = File::Temp->newdir;
    extract($case, $root, undef);
    write_file("$root/client.pl", $case->{client}) if defined $case->{client};
    my %base;
    for my $seed ($case->{seeds}->@*) {
        my $path = $seed->{file} // $case->{module};
        my $file = "$root/$path";
        my $source = read_file($file);
        my %seen;
        $seen{$_}++ for @{ $base{$file} //= diagnostics($root, $file) };
        write_file($file, replace_once($source, $seed->{edit}->@*));
        my @added = grep { --$seen{$_} < 0 } diagnostics($root, $file)->@*;
        write_file($file, $source);
        say join "\t", $path, $seed->{kind}, @added ? join(' | ', @added) : '-';
    }
}
