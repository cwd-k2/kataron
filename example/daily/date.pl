use Kataron;

sub next_year($date: Str): Str | Undef {
    return undef unless $date =~ /^(\d+)-(\d+)-(\d+)$/;
    my ($year, $month, $day) = ($1, $2, $3);
    return ($year + 1) . "-$month-$day";
}

my $result = next_year($ARGV[0] // '2026-12-25');
say $result if defined $result;
