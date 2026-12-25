use Kataron;

sub count_lines($path: Str): Int {
    open my $fh, '<', $path or die "$path: $!";
    my $count: Int = 0;
    while (my $line = <$fh>) {
        chomp $line;
        ++$count if length $line;
    }
    close $fh or die $!;
    return $count;
}

my $path: Str = shift // die "missing path\n";
say count_lines($path);
