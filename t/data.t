use v5.40;
use Test::More;
use Typist -runtime;
BEGIN {
    datatype Lookup => Found => 'Int', Missing => '()';
}
sub describe :Sig(Lookup -> Str) ($r) {
    match($r,Found=>sub ($id) { "id=$id" },Missing=>sub { "missing" })
}
is describe(Found(4)),"id=4";
is describe(Missing()),"missing";
eval { Found('bad') };like $@,qr/expected Int/;
eval { Missing(1) };like $@,qr/payload count/;
eval { match(Found(1),Found=>sub {1}) };like $@,qr/non-exhaustive/;
eval { match(Found(1),Bad=>sub {1}) };like $@,qr/invalid arm/;
done_testing;
