package Kataron::Dev::Corpus::Requirements;
use v5.36;
use Kataron::Dev::Corpus::Audit qw(key excess);
use List::Util qw(max min);
use Exporter 'import';
our @EXPORT_OK = qw(compare write_csv);

sub hints ($report) {
    my (%hints, %demands);
    for my $d ($report->{diagnostics}->@*) {
        next unless $d->{code} eq 'Unchecked';
        my $site = key($d->@{qw(file line column)});
        $hints{key($site, $d->{message})}++;
        if ($d->{message} =~ /^cannot verify argument (\d+) supports (.+)$/) {
            $demands{key($site, $1)}{$2}++;
        }
    }
    return (\%hints, \%demands);
}
sub kind ($ops) {
    return 'field' if $ops =~ /\{/;
    return 'index' if $ops =~ /\[/;
    return 'callback' if $ops =~ m{CALL/};
    return 'chain' if $ops =~ / -> /;
    return 'method';
}
sub by_position {
    my @x = split /\0/, $a;
    my @y = split /\0/, $b;
    return $x[0] cmp $y[0] || $x[1] <=> $y[1] || $x[2] <=> $y[2] || $x[3] <=> $y[3];
}
# Cancel identical obligations first, then pair changes at the same argument.
sub compare ($old, $new, $root, $archive) {
    my ($before, $left) = hints($old);
    my ($after, $right) = hints($new);
    my (%added, @rows);
    for my $hint (excess($after, $before)) {
        my ($file, $line, $col, $text) = @$hint;
        push $added{key($file,$line)}->@*, "$col $text";
    }
    my %sites = (%$left, %$right);
    for my $site (sort by_position keys %sites) {
        my ($path, $line, $col, $arg) = split /\0/, $site;
        my ($a, $b) = ($left->{$site} // +{}, $right->{$site} // +{});
        my @same;
        for my $op (sort keys %$a) {
            push @same, ($op) x min($a->{$op}, $b->{$op} // 0);
        }
        my @from = (@same, map { $_->[0] } excess($a, $b));
        my @to = (@same, map { $_->[0] } excess($b, $a));
        for my $i (0 .. max($#from, $#to)) {
            my ($x, $y) = ($from[$i] // '', $to[$i] // '');
            my $state = $x eq $y ? 'unchanged' : !$x ? 'introduced' : !$y ? 'cleared' : 'changed';
            push @rows, +{archive => $archive, file => $path =~ s{^\Q$root\E/}{}r,
                line => $line, column => $col, argument => $arg, kind => kind($x || $y),
                state => $state, before => $x, after => $y,
                new_hints_on_line => join('; ', @{$added{key($path, $line)} // []})};
        }
    }
    for my $side (['before', $old], ['after', $new]) {
        my ($field, $report) = @$side;
        my $expected = grep { $_->{message} =~ /^cannot verify argument .* supports / } $report->{diagnostics}->@*;
        die "Incomplete $field requirement audit\n" unless $expected == grep { length $_->{$field} } @rows;
    }
    return @rows;
}
sub quote_field ($text) {
    return $text unless $text =~ /[",\r\n]/;
    return '"'.($text =~ s/"/""/gr).'"';
}
sub write_csv ($path, $rows) {
    my @columns = qw(archive file line column argument kind state before after new_hints_on_line);
    open my $fh, '>:encoding(UTF-8)', $path or die "$path: $!";
    say {$fh} join ',', @columns;
    for my $row (@$rows) {
        say {$fh} join ',', map { quote_field($row->{$_}) } @columns;
    }
    close $fh or die $!;
}
1;
