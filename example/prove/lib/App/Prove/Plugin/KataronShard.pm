package App::Prove::Plugin::KataronShard;
use v5.40;
use Kataron;
use App::Prove ();

# Split an explicitly ordered test manifest. Reject empty shards because
# prove treats an empty argument list as a request to discover all tests.
sub partition($paths: ArrayRef<Str>, $part: Int, $total: Int): ArrayRef<Str> {
    die "invalid shard number\n" if $part < 1 || $part > $total;
    die "more shards than tests\n" if $total > scalar(@$paths);
    my $chosen: ArrayRef<Str> = [];
    my $slot = 1;
    for my $path (@$paths) {
        die "expected an explicit test file\n" unless $path =~ /\.t\z/ && -f $path;
        push @$chosen, $path if $slot == $part;
        $slot = $slot == $total ? 1 : $slot + 1;
    }
    return $chosen;
}

sub number($text: Str): Int {
    die "expected a positive shard number\n" unless $text =~ /\A[1-9][0-9]{0,8}\z/;
    return int($text);
}

sub load($class: Str, $config: +{ args: ArrayRef<Str>, app_prove: App::Prove }) {
    my $args = $config->{args};
    die "usage: -PKataronShard=PART,TOTAL\n" unless scalar(@$args) == 2;
    my $part = number($args->[0] // die "missing shard\n");
    my $total = number($args->[1] // die "missing count\n");
    my $paths = $config->{app_prove}->argv;
    my $selected = partition($paths, $part, $total);
    @$paths = @$selected;
    return 1;
}
1;
