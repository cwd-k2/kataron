use v5.36;
use FindBin;
use lib "$FindBin::Bin";
use PNGHeader ();

my $limit = shift @ARGV // '';
die "usage: budget.pl MAX_PIXELS FILE.png ...\n" unless @ARGV && $limit =~ /\A[1-9][0-9]{0,14}\z/;
my $failed = 0;
say "status\twidth\theight\tpixels\tpath";
for my $path (@ARGV) {
    my $result = PNGHeader::inspect($path);
    my $label = $path;
    $label =~ s/[\x00-\x1f\x7f]/?/g;
    if (!ref $result) {
        say "$result\t-\t-\t-\t$label";
        ++$failed;
        next;
    }
    my $w = $result->{width};
    my $h = $result->{height};
    my $pixels = $w * $h;
    my $status = $pixels > $limit ? 'over' : 'ok';
    ++$failed if $status eq 'over';
    say "$status\t$w\t$h\t$pixels\t$label";
}
exit 1 if $failed;
