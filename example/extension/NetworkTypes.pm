package NetworkTypes;
use v5.40;
use Typist::Library;

BEGIN {
    refine Port => 'Int', sub ($n) { 1 <= $n && $n <= 65535 };
    refine SystemPort => 'Port', sub ($n) { $n < 1024 };
    typedef MaybePort => 'Port?';
}
1;
