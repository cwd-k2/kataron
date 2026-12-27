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
