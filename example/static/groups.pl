package Example::Groups;
use v5.40;
use Kataron;

# add(2) is a function. It keeps the first argument for the next call.
def add($a: Int)($b: Int): Int { $a + $b }
def increment = add<1>;
def twice($f: Int -> Int, $n: Int): Int { $f->($f->($n)) }
def Count = twice(increment, 40);

def Pair<T: Type>($u: Type) = TupleRef<T, $u>;
def WithNumber = Pair(Int);
def Labelled = WithNumber<Str>;

# A static integer selects a type. The output comes from Perl.
def choose($n: Int): Type {
    if ($n == 42) { Labelled } else { Undef }
}
my $tag: choose(Count) = [42, 'ready'];
say join(':', @$tag);
