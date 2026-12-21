use v5.40;
use Typist;

sub port_or_default :T(Int? -> Int) ($port = undef) {
    $port // 8080
}

sub identity :T(<T> T -> T) ($value) { $value }

my $port = identity(port_or_default(0));
say $port;
say port_or_default();
