use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

{
    # No PATH search, subprocess, static checker, or Magic contracts by default.
    local $checker = "$dir/missing";
    runs(<<'PL', "before\nafter\ncheck\nwrong\narg\nstdin\ndata\n", 'original Perl process and phases');
BEGIN { print "before\n" }
use Kataron; sub id($x: Int): Int { $x }
BEGIN { say 'after' }
CHECK { say 'check' }
die if exists $INC{'Kataron/Checked.pm'} || exists $INC{'Kataron/Runtime.pm'};
die if $0 ne __FILE__ || __LINE__ != 6;
die if grep { exists $INC{$_} } qw(Type/Tiny.pm Moo.pm Mouse.pm Kataron/Provider/Objects.pm Kataron/Adapter/TypeTiny.pm);
my $bad: Int = id('wrong');
say $bad;
say $ARGV[0];
print scalar <STDIN>;
print <DATA>;
__DATA__
data
PL
}
runs(<<'PL', "42\nwrong\n", 'nested annotations, forward declaration and callback');
use Kataron;
use Kataron;
where<T: Type> (IsSubtype<T, Num>) {
  sub twice($n: T): Num { $n + $n }
}
sub apply<T: Type, E: Effect>[E]($x: T, $f: [E](T) -> T): T;
sub apply<
    T: Type, E: Effect
>[E]($x: T, $f: [E](T) -> T): T
    where Printable<T> { $f->($x) }
my $row
    : +{ a: ArrayRef<ArrayRef<Int>>, ..R } = +{a=>[[21]]};
say apply($row->{a}[0][0], sub ($x: Int): Int {twice($x)});
my ($a: Str, $b: Int) = ('unused', 'wrong');
say $b;
PL
runs(<<'PL', "42\n1\n1\n", 'value declarations, alternatives and executable predicates');
use Kataron;
package Some {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Some<T: Type>($v: T): Some<T> { bless +{value => $v}, 'Some' }
package None {
    def __PACKAGE__: Type;
}
sub None(): None { bless +{}, 'None' }
def Option<T: Type>: Type = Some<T> | None;
def Positive($n: Int): Prop = $n > 0;
def Even: Int -> Prop = def ($n: Int) { $n % 2 == 0 };
def printer: Printable<Int> = +{ show => sub ($v: Int): Str { "$v" } };
my $n = match(Some(42), Some => sub ($x) { $x->value }, None => sub ($none) { 0 });
say printer->{show}->($n);
say decide(Positive($n));
say decide(Even($n));
PL
runs(<<'PL', "sub f(\$x: Int): Int\nmy \$x: Str = 'hi';\n42\n", 'Perl owns quotes, POD, heredocs, eval and scope');
use Kataron;
say q{sub f($x: Int): Int};
print <<'TEXT';
my $x: Str = 'hi';
TEXT
=head1 sub ignored($n: Int): Int

=cut

eval q{ my $x: Int = 42; say $x }; die $@ if $@;
no Kataron;
die if eval q{my $n: Int = 2; 1};
PL
runs(<<'PL', "raw\n", 'unflagged extraction needs no resolved payload type');
use Kataron;
package Store::Key {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
BEGIN { say Store::Key::unwrap(bless +{value=>'raw'}, 'Store::Key') }
die if exists $INC{'Kataron/Compiler.pm'} || exists $INC{'Kataron/Boundary.pm'};
PL
runs(<<'PL', "42\n", 'package contract leaves Perl symbols and the data identifier alone');
use Kataron;
package Model {
    def __PACKAGE__: Type { id: Int }
    sub data($v) { $v }
}
die if Model->can('new') || Model->can('id');
say Model::data(42);
PL
runs(<<'PL', "42\n", 'static type functions never install Perl subs');
use Kataron;
def optional($t: Type): Type {
    return $t | Undef;
}
def Alias = def ($t: Type) { optional($t) };
def box = +{ value: Int };
def Answer = Int;
die if main->can('optional') || main->can('Alias') || main->can('box');
my $n: Answer = 42;
say $n;
PL
done_testing;
