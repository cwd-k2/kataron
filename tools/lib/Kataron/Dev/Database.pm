package Kataron::Dev::Database;
use v5.36;
use DBI 1.656;
use Kataron::Dev::IO qw(capture same);

# Explicit runtime probe only. Static catalog checks never load DBI.
# Sponge is shipped with DBI and needs neither credentials nor an SQL server.
sub probe ($dbh, $raise, $context, $kind, $rows) {
    my $label = "RaiseError=$raise $context $kind";
    my $calls = 0;
    my $attr = +{ rows => [@$rows], execute_hook => sub { ++$calls } };
    $attr->{NUM_OF_FIELDS} = 1 if $kind eq 'empty';
    # The error case deliberately leaves Sponge unable to infer a field count.
    my @result;
    my $ok = eval {
        if ($context eq 'scalar') {
            @result = (scalar $dbh->selectrow_array('select', $attr));
        } elsif ($context eq 'list') {
            @result = $dbh->selectrow_array('select', $attr);
        } else {
            $dbh->selectrow_array('select', $attr);
        }
        1;
    };
    my $error = $@;
    my $fails = $kind eq 'error';
    same($dbh->err ? 1 : 0, $fails ? 1 : 0, "$label error indicator");
    same($calls, $fails ? 0 : 1, "$label execution");
    if ($raise && $fails) {
        die "$label expected a driver exception\n" unless !$ok && $error =~ /NUM_OF_FIELDS/;
        return;
    }
    die "$label $error" unless $ok;
    if ($context eq 'scalar' && $kind eq 'multiple') {
        die "$label unexpected column\n" unless @result == 1 && grep { $_ eq $result[0] } $rows->[0]->@*;
        return;
    }
    my $first = $rows->[0] // [];
    my $expected = $context eq 'void' ? [] : $context eq 'scalar' ? [$first->[0]] : $first;
    same(\@result, $expected, $label);
}

sub run ($options) {
    my %cases = (value => [[42], [99]], null => [[undef]], empty => [], error => [], multiple => [[1, 2]]);
    for my $raise (0, 1) {
        my $dbh = DBI->connect('dbi:Sponge:', '', '', +{RaiseError => $raise, PrintError => 0})
            or die "Cannot connect to DBD::Sponge\n";
        for my $kind (sort keys %cases) {
            probe($dbh, $raise, $_, $kind, $cases{$kind}) for qw(scalar list void);
        }
        $dbh->disconnect;
    }
    same(capture($^X, 'tests/fixtures/ext/database.pl'), "MUG 1800 MUG 1800\n", 'unmodified client');
    say "DBI $DBI::VERSION passed scalar, list and void calls with both RaiseError modes";
}
1;
