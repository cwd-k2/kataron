package Example::Sequences;
use v5.40;
use Kataron;
use Kataron::Meta::Seq qw(sequence singleton take drop concat reverse_seq at elements size
    map_types map_defined map_nullable range replace final_item);

# Track the layout of a row as columns move. No Perl data is read here.
def Columns = sequence(TupleRef<Int, Str, Num>);
def Heading = take(Columns, 1);
def Body = drop(Columns, 1);
def Reordered = concat(Heading, reverse_seq(Body));
def Updated = replace(Reordered, 1, 1, singleton(Bool));
def Middle = range(Updated, 1, 1);
def Flag = at(Middle, 0);
def Last = final_item(Updated);
# Both ends of a finite sequence can be exceeded.
def Before = at(Updated, -4);
def After = at(Updated, 3);
def Width = size(Updated);

def Vectors = map_types(ArrayRef, map_defined(map_nullable(Columns)));
def Names = at(Vectors, 1);
# The length of an ArrayRef is unknown, so even index zero can be missing.
def Stream = sequence(ArrayRef<Str>);
def First = at(Stream, 0);
def Word = elements(Stream);

my $before: Before = undef;
my $after: After = undef;
my $active: Flag = !!1;
my $names: Names = ['Lin'];
my $end: Last = 'done';
my $first: First = undef;
my $word: Word = $first // $names->[0] // 'guest';
say "$word $end" if $active;
