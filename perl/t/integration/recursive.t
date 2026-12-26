use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

SKIP: {
    skip 'requires checker', 6 unless -x $checker;
    runs(<<'PL', "1\n1\nbad\nbad\nbad\n", 'recursive contracts inspect every payload, allow sharing and reject cycles');
use Kataron ':runtime';
data Tree<T: Type> = Leaf(T) | Branch(TupleRef<Tree<T>, Tree<T>>);
data Box<T: Type> = Box(T);
sub accepts($tree: Tree<Int>): Int { 1 }
sub unbox($thing: Box<Box<Int>>): Int { 1 }
my $leaf = Leaf(42);
my $shared = Branch([$leaf,$leaf]);
say accepts(Branch([$shared,$shared]));
say unbox(Box(Box(1)));
for my $check (sub { accepts(Branch([Leaf('oops'), Leaf('oops')])) },
               sub { unbox(Box(Box('oops'))) },
               sub { $shared->[1][1] = $shared; accepts($shared) }) {
    eval { $check->() };
    say $@ =~ /expected variant/ ? 'bad' : 'missed';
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
data Alternating<A: Type,B: Type> = Last(A) | Next(Alternating<B,A>);
sub start($x: Alternating<Int,Str>): Int { 1 }
say start(Next(Last('x')));
say start(Next(Next(Last(42))));
eval { start(Next(Next(Last('bad')))) };
say $@ =~ /expected variant/ ? 'bad' : 'missed';
PL
    runs(<<'PL', "ok\nbad\n", 'long recursive chains terminate and still check the final payload');
use Kataron ':runtime';
data Chain<T: Type> = Final(T) | Link(Chain<T>);
sub inspect_chain($x: Chain<Int>): Int { 1 }
for my $end (42, 'oops') {
    my $item = Final($end);
    for (1..128) { $item = Link($item) }
    eval { inspect_chain($item) };
    say $@ =~ /expected variant/ ? 'bad' : 'ok';
}
PL
    for my $flags (":runtime",":check :runtime") {
        open my $sample, '<', '../example/fold.pl' or die $!;
        my $src = do {local $/; <$sample>};
        runs($src =~ s/use Kataron;/use Kataron qw($flags);/r, "42\n12\n2:3:7\n", "recursive fold $flags");
    }
}
done_testing;
