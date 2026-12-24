use v5.40;
use Kataron;

sub port_or_default[Pure]($port: Int | Undef = undef): Int {
    $port // 8080
}

sub identity<T: Type>[Pure]($value: T): T { $value }

my $port = identity(port_or_default(0));
say $port;
say port_or_default();
