use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron;

package App::Result::Ok {
    use Mouse;
    def __PACKAGE__<T: Type>: Type { raw: T }
    has raw => (is => 'ro', required => 1, init_arg => 'item', reader => 'value');
    sub unwrap($self): T { $self->value }
}

class App::Result::Err {
    def __PACKAGE__<E: Type>: Type { error: E }
    field $error :param :reader;
    method reason(): E { $error }
}

def Result<T: Type, E: Type>: Type = App::Result::Ok<T> | App::Result::Err<E>;

sub lookup($id: Int): Result<Int, Str> {
    return App::Result::Err->new(error => 'missing') if $id < 0;
    return App::Result::Ok->new(item => $id);
}

sub show($r: Result<Int, Str>): Str {
    if ($r isa App::Result::Ok) { return "id=" . $r->unwrap }
    else { return $r->reason }
}

my $obj = lookup(42);
say show($obj);
say show(lookup(-1));
