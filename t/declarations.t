use v5.40;
use Test::More;
use Kataron -runtime;
use Kataron::Rules qw(rules_json);
use JSON::PP qw(decode_json);

type Id = Int;
type Pair(a, b) = {
    first: a, # a semicolon ; in a comment
    second: b
};
newtype Key = Id;
data Choice(a, b) = Both(Pair(a, b)) | Neither;
refine Positive = Id where sub ($x) {
    my $delimiter = q{;};
    $x > 0 && $delimiter eq ';'
};

effect Audit, Network;
instance Printable(Int);
instance Printable([a]) where Printable(a);
fact Start = edge(source, tree);
rule Direct = path(?x, ?y) where edge(?x, ?y);
goal path(source, tree);

BEGIN {
    die 'constructors were installed too late' unless Key::unwrap(Key(7)) == 7;
    my $name = 'Computed';
    my $base = 'Int';
    type $name = $base;
    type FromBlock = Int;
    for my $t (qw(Str Num)) {
        instance Printable($t);
    }
}
sub copy_id :T(Computed -> Id) ($x) { $x }
is copy_id(4), 4;
is Positive(2), 2;
eval { Positive(-1) };
ok $@, 'the native Perl predicate runs on construction';
is ref(Both({first => 1, second => 'two'})), 'main::Choice';
is ref(Neither()), 'main::Choice';
is +{type => 1, data => 2}->{type}, 1, 'Perl still autoquotes hash keys';
is q{type Invalid = X;}, 'type Invalid = X;', 'quoted text stays untouched';
my $doc = decode_json(rules_json());
is_deeply $doc->{goals}, [[qw(path source tree)]];
my %rules = map { $_->{name} => $_ } @{$doc->{rules}};
is_deeply $rules{Direct}{head}, ['path', '?x', '?y'];
ok $rules{'instance Printable(Str)'}, 'computed provider';
ok $rules{'effect Audit'}, 'ordinary provider';
eval q{type Broken = Unbound;};
like $@, qr/unknown type/, 'bad type rejected at compile time';
eval q{prove Int <: Num;};
like $@, qr/prove requires/, 'a proof request requires static checking';
done_testing;
