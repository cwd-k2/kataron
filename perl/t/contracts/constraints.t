use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron qw(:check :runtime);
impl Display<Int> = axiom();
impl<A: Type> Display<ArrayRef<A>> = axiom() where Display<A>;
impl<A: Type, B: Type> Pair<A,B> = axiom() where Display<A> & Display<B>;
def proof: Pair<Int, ArrayRef<Int>> = auto_prove();
sub twice<A: Type>($n: A): Num where IsSubtype<A, Num> { $n + $n }
is twice(4), 8, 'signature including a bound';
sub render<A: Type>($input: A): Str where Display<A> { 'ok' }
is render([1]), 'ok', 'conditional implementation';
done_testing;
