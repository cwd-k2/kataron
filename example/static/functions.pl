package Example::Functions;
use v5.40;
use Kataron;

# Apply a constructor, a type operation or a lambda through the same parameter.
def optional($t: Type): Type { $t | Undef }
def Maybe = optional;
def Box = def<T: Type> { +{ value: T } };

def twice($f: Type -> Type, $t: Type): Type {
    my $once = $f->($t);
    return $f->($once);
}

def Matrix = twice(ArrayRef, Int);
def MaybeNote = twice<Maybe, Str>;
def Wrapped = twice(def ($t: Type) { Box($t) }, Int);

my $grid: Matrix = [[21]];
my $note: MaybeNote = undef;
my $item: Wrapped = +{ value => +{ value => 21 } };
my $row = $grid->[0] // die "empty grid";
my $sum = ($row->[0] // 0) + $item->{value}{value};
say $sum;
say $note // 'no note';
