use Kataron;
use JSON::PP qw(decode_json);

def Config: Type = +{ items: ArrayRef<Int> };

sub total($config: Config): Int {
    my $sum: Int = 0;
    $sum += $_ for @{$config->{items}};
    return $sum;
}

my $data: Config = decode_json('{"items":[2,3]}');
say total($data);
