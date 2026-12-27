use v5.40;
use Test::More;
use JSON::PP qw(decode_json);
use Kataron::Rules qw(rules_json);
use Kataron::Rules::Types qw(operator Type Seq Index);

sub tail_value ($items) { $items->at(-1) }
sub id_value ($row) { $row->field('id')->defined }
sub choose ($items) { $items ? $items : $items->reverse }
sub not_an_operand ($items) { return 42 }
sub bad_index ($items) { $items->take('oops') }
my @errors;
BEGIN {
    operator \&tail_value, Seq;
    operator \&id_value, Type;
    for my $code (\&choose, \&not_an_operand, \&bad_index) {
        eval { operator $code, Seq };
        push @errors, $@;
    }
}
my $manifest = decode_json(rules_json());
is scalar @{$manifest->{rules}}, 2, 'only complete definitions registered';
is_deeply $manifest->{rules}[0]{body}[0], [qw(const v0 Key id)], 'literal key';
is_deeply $manifest->{rules}[1]{body}[0], [qw(const v0 Index -1)], 'literal offset';
like $errors[0], qr/symbolic branch/, 'symbolic conditions cannot choose a Perl branch';
like $errors[1], qr/expected an operand/, 'ordinary Perl values cannot escape into the operator';
like $errors[2], qr/invalid literal/, 'invalid index';
operator \&choose, Seq;
is_deeply decode_json(rules_json()), $manifest, 'late registration has no effect';
done_testing;
