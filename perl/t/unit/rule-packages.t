use v5.40;
use Test::More;
use JSON::PP qw(decode_json);
use Sub::Util qw(subname);
use Kataron::Rules qw(rules_json);

my (@errors, $runs);
package Example::Types {
    use Kataron::TypeLibrary;
    BEGIN {
        operator 'item', [Seq, Index], sub ($xs, $i) {
            ++$runs;
            return $xs->at($i);
        };
        operator 'first', [Seq], sub ($xs) { item($xs, 0) };
        operator 'maybe', [Seq], sub ($xs) { first($xs)->nullable };
        eval { operator 'item', [Type], sub ($x) { $x } };
        push @errors, $@;
        eval { operator 'bad-kind', [Seq], sub ($x) { $x } };
        push @errors, $@;
        eval { operator 'wrong', [Seq], sub ($xs) { item($xs) } };
        push @errors, $@;
    }
}
package Example::Rules {
    use Kataron::Rules::For 'App::One';
    sub readable ($v) { $v->defined }
    BEGIN {
        result 'find', \&Example::Types::maybe;
        result 'tag', [Type], \&readable;
        result 'get', [Type, Key], sub ($row, $k) { $row->field($k) };
        eval { result 'find', \&Example::Types::first };
        push @errors, $@;
        eval { result 'bad', \&readable };
        push @errors, $@;
        eval { result 'bad', ['Whatever'], \&readable };
        push @errors, $@;
        eval { result 'bad', [Type, Key], \&readable };
        push @errors, $@;
        result 'bad', [Type], \&readable;
        my $inputs = [Type];
        result 'stable', $inputs, sub ($x) {
            @$inputs = (Key, Index);
            return $x;
        };
    }
}
package More::Rules {
    use Kataron::Rules::For 'App::Two';
    BEGIN { result 'find', \&Example::Types::first }
}
package Conflict {
    sub Seq () { 'reserved' }
    BEGIN {
        eval { Kataron::Rules::For->import('App::Three') };
        push @errors, $@;
    }
}
package Invalid {
    BEGIN {
        eval { Kataron::Rules::For->import('Foo::') };
        push @errors, $@;
    }
}
is $runs, 1, 'composition records a call without re-running its body';
is subname(\&Example::Rules::readable), 'Example::Rules::readable', 'a helper retains its own name';
ok !main->can('result') && !main->can('Type') && !main->can('operator'), 'no ambient imports';
ok !App::One->can('result') && !App::One->can('find'), 'target package untouched';
ok !Conflict->can('result') && !Conflict->can('Key'), 'no partial import on collision';
ok !Example::Rules->can('operator') && !Example::Types->can('result'), 'separate package roles';
ok !Example::Types->can('wrong'), 'failed declaration not published';
my @want = (qr/already defined/, qr/unqualified/, qr/wrong arity/, qr/duplicate result/,
    qr/published type operator/, qr/invalid input kind/, qr/Too many arguments/,
    qr/already defined/, qr/target package/);
like $errors[$_], $want[$_], "invalid declaration $_" for 0 .. $#want;
my %rules = map { $_->{name} => $_ } decode_json(rules_json())->{rules}->@*;
is_deeply $rules{'operator Example::Types::first'}{body},
    [[qw(const v0 Index 0)], [qw(let v1 Example::Types::item p0 v0)], [qw(return v1)]],
    'nested call accepts a literal';
is_deeply $rules{'result App::One::get Example::Rules::get'}{body},
    [[qw(call App::One::get)], [qw(arity 2)], [qw(type 0 ?v0)], [qw(literal 1 ?v1)]],
    'ordered inputs and exact arity';
ok exists $rules{'result App::One::find Example::Types::maybe'}
    && exists $rules{'result App::Two::find Example::Types::first'}, 'targets isolated';
ok !exists $rules{'operator Example::Types::wrong'}, 'malformed call not saved';
is_deeply $rules{'result App::One::stable Example::Rules::stable'}{body},
    [[qw(call App::One::stable)], [qw(arity 1)], [qw(type 0 ?v0)]],
    'mutating the input list inside a callback cannot change its published signature';
done_testing;
