use v5.40;
use Kataron;
use Local::Nested ();

my $n: Int | Undef = Local::Nested::first_leaf([[42]]);
my $s: Str | Undef = Local::Nested::first_leaf([[['ok']]]);
say $n;
say $s;
