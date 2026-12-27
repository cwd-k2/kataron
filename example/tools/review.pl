use v5.36;

# Read ordinary (non -z) git diff --numstat. Keep the path field opaque,
# including Git's quoting and rename notation.
my $limit = shift @ARGV;
die "usage: git diff --numstat | perl review.pl [line-limit]\n"
    if @ARGV || (defined $limit && $limit !~ /\A[0-9]{1,9}\z/);

my $files = 0;
my $binary = 0;
my $added = 0;
my $removed = 0;
my $largest = 0;
my $path = '';
while (my $row = <STDIN>) {
    $files++;
    $row =~ s/\r?\n\z//;
    if ($row =~ /\A-\t-\t[^\t\x00]+\z/) {
        $binary++;
        next;
    }
    die "invalid numstat at line $files\n"
        unless $row =~ /\A([0-9]{1,12})\t([0-9]{1,12})\t([^\t\x00]+)\z/;
    my ($plus, $minus, $name) = (int($1), int($2), $3);
    $added += $plus;
    $removed += $minus;
    my $size = $plus + $minus;
    if ($size > $largest) {
        $largest = $size;
        $path = $name;
    }
}
close STDIN or die "read numstat: $!\n";
my $total = $added + $removed;
say "files=$files binary=$binary added=$added removed=$removed changed=$total";
say "largest=$largest\t$path" if $largest;
exit 1 if defined $limit && $total > int($limit);
