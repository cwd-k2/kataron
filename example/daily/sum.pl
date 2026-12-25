use Kataron;

sub amount($row: Str): Int | Undef {
    my ($name, $value) = split /\t/, $row;
    return undef unless defined $value && $value =~ /^\d+$/;
    return int($value);
}

my $sum: Int = 0;
while (my $row = <STDIN>) {
    chomp $row;
    my $value = amount($row);
    next unless defined $value;
    $sum += $value;
}
say $sum;
