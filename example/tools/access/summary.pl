use v5.36;
use AccessLog ();

my (%requests, %bytes, %missing);
my $line = 0;
my $invalid = 0;
while (my $text = <STDIN>) {
    ++$line;
    my $entry = AccessLog::parse($text);
    if (!defined $entry) {
        ++$invalid;
        next;
    }
    my $code = $entry->{status};
    $requests{$code}++;
    my $size = $entry->{bytes};
    if (defined $size) {
        $bytes{$code} += $size;
    } else {
        $missing{$code}++;
    }
}
close STDIN or die "read log: $!\n";
say "status\trequests\tknown_bytes\tmissing_sizes";
for my $code (sort keys %requests) {
    my $total = $bytes{$code} // 0;
    my $unknown = $missing{$code} // 0;
    say "$code\t$requests{$code}\t$total\t$unknown";
}
if ($invalid) {
    warn "rejected $invalid of $line log lines\n";
    exit 1;
}
