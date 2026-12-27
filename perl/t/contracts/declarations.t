use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';
use Kataron::Rules qw(add_fact add_rule add_goal rules_json);
use JSON::PP qw(decode_json);
def Id: Type = Int;
def Pair<A: Type, B: Type>: Type = +{
    first: A, # a semicolon ; in a comment
    second: B
};
package Key {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub Key($v: Int): Key { bless +{value => $v}, 'Key' }
package Both {
    def __PACKAGE__<A: Type, B: Type>: Type { value: +{ first: A, second: B } }
    sub value($self): +{ first: A, second: B } { $self->{value} }
}
sub Both<A: Type, B: Type>($v: +{ first: A, second: B }): Both<A,B> { bless +{value => $v}, 'Both' }
package Neither {
    def __PACKAGE__: Type;
}
sub Neither(): Neither { bless +{}, 'Neither' }
def Choice<A: Type, B: Type>: Type = Both<A,B> | Neither;
def Positive: Type = Id { $_ > 0 };
BEGIN {
    die 'constructors were installed too late' unless Key::unwrap(Key(7)) == 7;
    def FromBlock: Type = Int;
    add_fact 'Start', [qw(edge source tree)];
    add_rule 'Direct', [path => '?x', '?y'], [edge => '?x', '?y'];
    add_goal [qw(path source tree)];
}
sub copy_id($x: FromBlock): Id { $x }
sub positive($x: Positive): Id { $x }
is copy_id(4), 4;
is positive(2), 2;
eval { positive(-1) };
ok $@, 'the native Perl predicate runs on input';
is ref(Both(+{first => 1, second => 'two'})), 'Both';
is ref(Neither()), 'Neither';
is +{type => 1, data => 2}->{type}, 1, 'Perl still autoquotes hash keys';
is q{def Invalid: Type = X;}, 'def Invalid: Type = X;', 'quoted text stays untouched';
my $doc = decode_json(rules_json());
is_deeply $doc->{goals}, [[qw(path source tree)]];
my %rules = map { $_->{name} => $_ } @{$doc->{rules}};
is_deeply $rules{Direct}{head}, ['path', '?x', '?y'];
done_testing;
