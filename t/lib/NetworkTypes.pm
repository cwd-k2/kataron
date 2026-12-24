package NetworkTypes;
use v5.40;
use Kataron::Library;

refine Port = Int where sub ($n) { 1 <= $n && $n <= 65535 };
refine SystemPort = Port where sub ($n) { $n < 1024 };
type MaybePort = Port?;
sub check_port ($n) { Port($n) }
1;
