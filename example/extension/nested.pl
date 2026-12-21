use v5.40;
use Typist -check;
use Local::Nested ();

my $n :Sig(Int?) = Local::Nested::first_leaf([[42]]);
my $s :Sig(Str?) = Local::Nested::first_leaf([[['ok']]]);
say $n;
say $s;
