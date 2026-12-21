use v5.40;
use Kataron -check;
use Local::Nested ();

my $n :T(Int?) = Local::Nested::first_leaf([[42]]);
my $s :T(Str?) = Local::Nested::first_leaf([[['ok']]]);
say $n;
say $s;
