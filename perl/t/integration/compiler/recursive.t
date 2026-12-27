use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

SKIP: {
    skip 'requires checker', 6 unless -x $checker;
    runs(<<'PL', "1\n1\nbad\nbad\nbad\n", 'recursive contracts inspect every payload, allow sharing and reject cycles');
use Kataron ':runtime';
package Leaf {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Leaf<T: Type>($v: T): Leaf<T> { bless +{value => $v}, 'Leaf' }
package Branch {
    def __PACKAGE__<T: Type>: Type { value: TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>> }
    sub value($self): TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>> { $self->{value} }
}
sub Branch<T: Type>($v: TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>>): Branch<T> { bless +{value => $v}, 'Branch' }
def Tree<T: Type>: Type = Leaf<T> | Branch<T>;
package Box {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Box<T: Type>($v: T): Box<T> { bless +{value => $v}, 'Box' }
sub accepts($tree: Tree<Int>): Int { 1 }
sub unbox($thing: Box<Box<Int>>): Int { 1 }
my $leaf = Leaf(42);
my $shared = Branch([$leaf,$leaf]);
say accepts(Branch([$shared,$shared]));
say unbox(Box(Box(1)));
for my $check (sub { accepts(Branch([Leaf('oops'), Leaf('oops')])) },
               sub { unbox(Box(Box('oops'))) },
               sub { $shared->{value}[1] = $shared; accepts($shared) }) {
    eval { $check->() };
    say $@ =~ /expected (?:union|object)/ ? 'bad' : 'missed';
}
PL
    runs(<<'PL', "2:3\nanswer\nrejected\n", 'generic categories distinguish numeric strings and preserve dual values');
use Scalar::Util qw(dualvar);
use Kataron ':runtime';
sub join_strings<T: Type>($a: T, $b: T): T { "$a:$b" }
sub first<T: Type>($a: T, $b: T): T { $a }
say join_strings('2','3');
say first(dualvar(42,'answer'),42);
eval { first(42,'oops') };
say $@ =~ /expected var/ ? 'rejected' : 'missed';
PL
    runs(<<'PL', "1\n1\nbad\n", 'recursive type arguments can alternate between two specializations');
use Kataron ':runtime';
package Last {
    def __PACKAGE__<A: Type>: Type { value: A } }
package Next {
    def __PACKAGE__<A: Type,B: Type>: Type { value: Last<B> | Next<B,A> } }
def Alternating<A: Type,B: Type>: Type = Last<A> | Next<A,B>; sub Last($v) { bless +{value=>$v}, 'Last' }
sub Next($v) { bless +{value=>$v}, 'Next' }
sub start($x: Alternating<Int,Str>): Int { 1 }
say start(Next(Last('x')));
say start(Next(Next(Last(42))));
eval { start(Next(Next(Last('bad')))) };
say $@ =~ /expected (?:union|object)/ ? 'bad' : 'missed';
PL
    runs(<<'PL', "ok\nbad\n", 'long recursive chains terminate and still check the final payload');
use Kataron ':runtime';
package Final {
    def __PACKAGE__<T: Type>: Type { value: T } }
package Link {
    def __PACKAGE__<T: Type>: Type { value: Final<T> | Link<T> } }
def Chain<T: Type>: Type = Final<T> | Link<T>; sub Final($v) { bless +{value=>$v}, 'Final' }
sub Link($v) { bless +{value=>$v}, 'Link' }
sub inspect_chain($x: Chain<Int>): Int { 1 }
for my $end (42, 'oops') {
    my $item = Final($end);
    for (1..128) { $item = Link($item) }
    eval { inspect_chain($item) };
    say $@ =~ /expected (?:union|object)/ ? 'bad' : 'ok';
}
PL
    for my $flags (":runtime",":check :runtime") {
        open my $sample, '<', '../example/fold.pl' or die $!;
        my $src = do {local $/; <$sample>};
        runs($src =~ s/use Kataron;/use Kataron qw($flags);/r, "42\n12\n2:3:7\n", "recursive fold $flags");
    }
}
done_testing;
