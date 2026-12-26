use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';
data Lookup = Found(Int) | Missing;
sub describe($r: Lookup): Str {
    match($r,Found=>sub ($id) { "id=$id" },Missing=>sub { "missing" })
}
is describe(Found(4)),"id=4";
is describe(Missing()),"missing";
eval { Found('bad') };like $@,qr/expected Int/;
eval { Missing(1) };like $@,qr/Too many arguments/;
eval { match(Missing(),Found=>sub {1}) };like $@,qr/missing arm/;
eval { match(Found(1),Bad=>sub {1}) };like $@,qr/missing arm/;
done_testing;
