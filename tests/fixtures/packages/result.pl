package Ok {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Ok<T: Type>($v: T): Ok<T> { bless +{value => $v}, 'Ok' }
package Err {
    def __PACKAGE__<E: Type>: Type { value: E }
    sub value($self): E { $self->{value} }
}
sub Err<E: Type>($v: E): Err<E> { bless +{value => $v}, 'Err' }
def Result<T: Type, E: Type>: Type = Ok<T> | Err<E>;
