use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';
package Found {
    def __PACKAGE__: Type { value: Int }
    sub value($self): Int { $self->{value} }
}
sub Found($v: Int): Found { bless +{value => $v}, 'Found' }
package Missing {
    def __PACKAGE__: Type;
}
sub Missing(): Missing { bless +{}, 'Missing' }
def Lookup: Type = Found | Missing;
sub describe($r: Lookup): Str {
    match($r,Found=>sub ($found) { "id=" . $found->value },Missing=>sub ($missing) { "missing" })
}
is describe(Found(4)),"id=4";
is describe(Missing()),"missing";
eval { Found('bad') };like $@,qr/expected Int/;
eval { Missing(1) };like $@,qr/Too many arguments/;
eval { match(Missing(),Found=>sub {1}) };like $@,qr/missing arm/;
eval { match(Found(1),Bad=>sub {1}) };like $@,qr/missing arm/;
done_testing;
