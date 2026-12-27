package Kataron::Dev::Corpus::Libraries;
use v5.36;
use File::Basename qw(basename);
use File::Temp;
use List::Util qw(sum);
use Kataron::Dev::IO qw(read_file json);
use Kataron::Dev::Corpus::Source qw(dataset extract);
use Kataron::Dev::Corpus::Runner qw(check measure);
use Kataron::Dev::Corpus::Audit qw(audit compare_types coverage);
use Kataron::Dev::Corpus::Controls qw(guarded profiles annotation);
use Kataron::Dev::Corpus::Requirements qw(compare write_csv);

sub exercise ($case, $args, $rows) {
    my $root = File::Temp->newdir;
    my $files = extract($case, $root, $args->{archives});
    my ($raw, $stats) = measure($args, $files);
    if ($args->{survey}) {
        # Keep each release independent. Incorrectly inferred missing slots
        # in CGI used to inflate the aggregate count of complete declarations.
        my $min = $case->{min_complete} // die "Missing declaration floor for $case->{archive}\n";
        die "Incomplete declarations in $case->{archive}\n"
            if $stats->{declarations} - $stats->{partial} < $min;
    }
    my %out = (archive => basename($case->{archive}), files => scalar @$files, raw => $stats);
    $out{lines} = sum(map { my $s = read_file($_); scalar(split /\n/, $s, -1) - ($s =~ /\n\z/ ? 1 : 0) } @$files);
    $out{audited} = audit($root, $out{archive}, $raw);
    $out{functions} = sum(values coverage($raw)->%*);
    if ($args->{baseline}) {
        my $old = check($args->{baseline}, $files);
        $out{baseline} = compare_types($old, $raw);
        my @demands = compare($old, $raw, $root, $out{archive});
        $out{requirements} = +{};
        $out{requirements}{$_->{state}}++ for @demands;
        push @$rows, @demands;
    }
    if (grep { $_ eq 'DBI.pm' } $case->{extra}->@*) {
        profiles($args, $root, $files, $raw, \%out);
    } elsif ($raw->{errors} && !$args->{survey}) {
        $out{guarded} = guarded($args, $root, $files, coverage($raw));
    }
    annotation($args, $root, $case, $files, $raw, \%out);
    return \%out;
}
# Historical regression limits are secondary to the exact per-site ledger,
# retained declarations and negative controls.
sub verify ($cases, $survey) {
    my $total = sub ($key) { sum(map { $_->{$key} } @$cases) };
    my $sum = sub ($mode, $key) { sum(map { $_->{$mode}{$key} } @$cases) };
    my $decls = $sum->('raw','declarations');
    die "Incomplete declarations\n" if $decls < ($survey ? 4266 : 29024)
        || (!$survey && $decls - $sum->('raw','partial') < 7860);
    for my $mode (qw(raw typed)) {
        die "Unresolved methods\n" if $sum->($mode,'unresolved_methods') > ($survey ? 355 : 4300);
        die "Unverified calls\n" if $sum->($mode,'unverified_calls') > ($survey ? 10 : 340);
        die "Unchecked regression\n" if $sum->($mode,'unchecked') > ($survey ? 1200 : 7550);
    }
    die "Incomplete corpus\n" unless @$cases == ($survey ? 4 : 18)
        && $total->('files') == ($survey ? 62 : 859) && $total->('audited') == ($survey ? 59 : 239);
    die "Function coverage regression\n" if !$survey && $total->('functions') < 6559;
}
sub run ($args) {
    $args->{runs} //= 3;
    die "Runs must be positive\n" if $args->{runs} < 1;
    my $audit = $args->{'requirements-audit'};
    die "Requirement audit needs --baseline\n" if $audit && !$args->{baseline};
    my (@rows, @cases);
    for my $case (dataset($args->{survey} ? 'survey' : 'releases')->@*) {
        my $item = exercise($case, $args, \@rows);
        push @cases, $item;
        say json($item);
    }
    verify(\@cases, $args->{survey});
    write_csv($audit, \@rows) if $audit;
}
1;
