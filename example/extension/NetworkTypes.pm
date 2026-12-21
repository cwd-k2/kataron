package NetworkTypes;
use v5.40;
use Kataron::Library;

BEGIN {
    refine Port => 'Int', sub ($n) { 1 <= $n && $n <= 65535 };
    refine SystemPort => 'Port', sub ($n) { $n < 1024 };
    type MaybePort => 'Port?';
}
1;
