use Kataron;

# Implication introduction and elimination with lexical proof variables.
def compose<A: Prop, B: Prop, C: Prop, D: Prop>:
    ((A) -> B, (B) -> C, (C) -> D) -> ((A) -> D)
    = sub ($f, $g, $h) { sub ($x) { $h->($g->($f->($x))) } };
def distribute<A: Prop, B: Prop, C: Prop>:
    ((A, B) -> C, (A) -> B) -> ((A) -> C)
    = sub ($f, $g) { sub ($x) { $f->($x, $g->($x)) } };
def swap<A: Prop, B: Prop, C: Prop>:
    ((A, B) -> C) -> ((B, A) -> C)
    = sub ($f) { sub ($y, $x) { $f->($x, $y) } };
# A pair encoded by a continuation can be consumed in reverse order.
def rotate<A: Prop, B: Prop, C: Prop>:
    ((((A, B) -> C) -> C)) -> (((B, A) -> C) -> C)
    = sub ($p) { sub ($k) { $p->(sub ($x, $y) { $k->($y, $x) }) } };
# Sequence computations with a common answer proposition R.
def bind<A: Prop, B: Prop, R: Prop>:
    (((A) -> R) -> R, (A) -> (((B) -> R) -> R)) -> (((B) -> R) -> R)
    = sub ($m, $f) { sub ($k) { $m->(sub ($x) { $f->($x)->($k) }) } };
def twice<A: Prop>:
    ((A) -> A) -> ((A) -> A)
    = sub ($f) { sub ($x) { $f->($f->($x)) } };

# The only primitive instances are Int and Str.
def TreeOK: Type -> Prop = axiom();
impl TreeOK<Int> = axiom();
impl TreeOK<Str> = axiom();
impl<A: Type, B: Type> TreeOK<Tuple<A, B>> = axiom() where TreeOK<A> & TreeOK<B>;
impl<A: Type> TreeOK<ArrayRef<A>> = axiom() where TreeOK<A>;

# These five obligations produce replayable certificates.
def deep: TreeOK<Tuple<ArrayRef<Tuple<Int, Str>>, Tuple<ArrayRef<Int>, ArrayRef<Str>>>> = auto_prove();
def hypothesis: Implies<TreeOK<Num>, TreeOK<Tuple<ArrayRef<Num>, ArrayRef<ArrayRef<Num>>>>> = auto_prove();
def nested: Implies<TreeOK<Num>, Implies<TreeOK<Bool>, TreeOK<Tuple<Num, Bool>>>> = auto_prove();
def choice: TreeOK<Num> | (TreeOK<Int> & TreeOK<Str>) = auto_prove();
def covariance: IsSubtype<[Pure](+{ n: Int }) -> +{ value: Int, other: Str }, [IO](+{ n: Int, more: Str }) -> +{ value: Int }> = auto_prove();
