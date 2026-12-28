package Example::Validation;
use v5.40;
use Kataron ':runtime';

package Accepted {
    def __PACKAGE__<T: Type>: Type { value: T }
}
sub Ok<T: Type>($v: T): Accepted<T> { bless +{ value => $v }, 'Accepted' }
package Rejected {
    def __PACKAGE__<E: Type>: Type { value: E }
}
sub Err<E: Type>($v: E): Rejected<E> { bless +{ value => $v }, 'Rejected' }
def Result<T: Type, E: Type>: Type = Accepted<T> | Rejected<E>;
def Positive = Int { $_ > 0 };
for my $x (-1, 42) {
    say match(validate<Positive>($x),
        Accepted => sub ($value) { 'ok' },
        Rejected => sub ($error) { 'bad' },
    );
}
