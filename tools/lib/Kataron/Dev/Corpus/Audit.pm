package Kataron::Dev::Corpus::Audit;
use v5.36;
use File::Basename qw(basename);
use Exporter 'import';
use Kataron::Dev::IO qw(read_file same);
our @EXPORT_OK = qw(errors excess audit compare_types coverage check_coverage ledger key);

# Ledgers have a single physical line per record and doubled quotes.
sub fields ($line) {
    my @row;
    $line .= ',';
    while ($line =~ /\G(?:"((?:[^"]|"")*)"|([^,"]*)),/gc) {
        push @row, defined($1) ? $1 =~ s/""/"/gr : $2;
    }
    die "Malformed audit row: $line\n" unless (pos($line) // 0) == length($line);
    return @row;
}
sub ledger ($scripts) {
    my @rows;
    for my $file (glob 'tools/bench/corpus/audit/*.csv') {
        next if !!($file =~ /-scripts\.csv$/) != !!$scripts;
        my ($header, @lines) = split /\r?\n/, read_file($file);
        my @keys = fields($header);
        for my $line (@lines) {
            my @values = fields($line);
            die "$file: invalid column count\n" if @keys != @values;
            my %row;
            @row{@keys} = @values;
            push @rows, \%row;
        }
    }
    return \@rows;
}
sub key (@values) { join "\0", @values }
sub errors ($report, $filter = sub { 1 }) {
    my %result;
    for my $d ($report->{diagnostics}->@*) {
        next unless $d->{severity} eq 'error' && $filter->($d);
        $result{key($d->@{qw(file line column code message)})}++;
    }
    return \%result;
}
# Multiset subtraction preserves independent obligations at one source site.
sub excess ($new, $old) {
    my @out;
    for my $k (sort keys %$new) {
        my $count = $new->{$k} - ($old->{$k} // 0);
        push @out, ([split /\0/, $k, -1]) x $count if $count > 0;
    }
    return @out;
}
sub coverage ($report) {
    my %out;
    for my $s ($report->{types}->@*) {
        $out{key($s->@{qw(file name)})}++ unless $s->{name} =~ /^[\$\@%]/;
    }
    return \%out;
}
sub check_coverage ($previous, $report) {
    my @missing = excess($previous, coverage($report));
    die "Declaration lost: @{$missing[0]}\n" if @missing;
}
# A reviewed change from error to uncertainty is still an obligation.
# Require the exact hint, including its multiplicity, at the same site.
sub verify_hints ($site, $messages, $row) {
    if (($row->{outcome} // '') eq 'unverified') {
        die "Invalid hint record $site\n" unless $row->{code} eq 'Unchecked';
        same($messages, [$row->{diagnostic}], $site);
        return;
    }
    my $limit = $row->{prior_unchecked} // $row->{unchecked};
    die "New hint at $site\n" if @$messages > $limit;
}
sub audit ($root, $name, $report, $scripts = 0) {
    state %ledgers;
    my $rows = $ledgers{$scripts} //= ledger($scripts);
    my (%hints, %want);
    my $count = 0;
    for my $d ($report->{diagnostics}->@*) {
        next unless $d->{code} eq 'Unchecked';
        push $hints{key($d->@{qw(file line column)})}->@*, $d->{message};
    }
    for my $row (@$rows) {
        next unless $scripts ? $name eq $row->{file} : $name =~ /^\Q$row->{distribution}\E\.(?:tar\.gz|tgz)$/;
        $count++;
        my $path = "$root/$row->{file}";
        die "Missing audit source $path\n" unless -f $path;
        my $site = key($path, $row->@{qw(line column)});
        verify_hints("$path:$row->{line}:$row->{column}", $hints{$site} // [], $row);
        my $id = key($site, $row->@{qw(code diagnostic)});
        if ($scripts) { $want{$id}++ }
        elsif ($row->{outcome} =~ /^(?:retain|review)$/) { $want{$id} = 1 }
    }
    same(errors($report), \%want, $name);
    return $count;
}
sub partial ($report) {
    return +{ map { key($_->@{qw(file line column name)}) => ($_->{type} =~ /Unchecked/ ? 1 : 0) } $report->{types}->@* };
}
sub compare_types ($old, $new) {
    my ($before, $after) = map { partial($_) } ($old, $new);
    my @common = grep { exists $after->{$_} } keys %$before;
    return +{
        errors => $old->{errors}, unchecked => $old->{unchecked}, shared => scalar @common,
        became_complete => scalar(grep { $before->{$_} && !$after->{$_} } @common),
        became_partial => scalar(grep { !$before->{$_} && $after->{$_} } @common),
    };
}
1;
