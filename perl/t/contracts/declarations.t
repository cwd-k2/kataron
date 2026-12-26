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
data Key = Key(Id);
data Choice<A: Type, B: Type> = Both(Pair<A, B>) | Neither;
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
is ref(Both({first => 1, second => 'two'})), 'main::Choice';
is ref(Neither()), 'main::Choice';
is +{type => 1, data => 2}->{type}, 1, 'Perl still autoquotes hash keys';
is q{def Invalid: Type = X;}, 'def Invalid: Type = X;', 'quoted text stays untouched';
my $doc = decode_json(rules_json());
is_deeply $doc->{goals}, [[qw(path source tree)]];
my %rules = map { $_->{name} => $_ } @{$doc->{rules}};
is_deeply $rules{Direct}{head}, ['path', '?x', '?y'];
done_testing;
