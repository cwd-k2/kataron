use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';

def Network: Effect = axiom();
def Audit: Effect = axiom();
impl Offline<Audit | IO> = axiom();
impl<E: Effect> Allowed<E> = axiom() where Offline<E>;
sub run<a: Type, e: Effect>[e]($f: [e]() -> a): a where IsSubset<e, IO> { $f->() }
is run(sub { 42 }),42;
sub keep<r: Row>($x: +{ id: Int, ..r }): +{ id: Int, ..r } { $x }
sub drop_tail<r: Row>($x: +{ id: Int, ..r }): +{ id: Int, ..r } { +{id=>$x->{id}} }
sub wrong_tail<r: Row>($x: +{ id: Int, ..r }): +{ id: Int, ..r } { +{%$x, name=>42} }
my %row = (id=>1,name=>'ok');
is keep(\%row)->{name},'ok';
is keep(+{id=>3,other=>4})->{other},4;
for my $f (\&drop_tail, \&wrong_tail) {
    eval { my $bad=$f->(\%row) };
    like $@, qr/return expected record/;
}
done_testing;
