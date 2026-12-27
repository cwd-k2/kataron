package Kataron::Runtime::Scalar;
use v5.40;
use Kataron::Boundary ();

sub TIESCALAR ($class, $type, $vars, $boundary = 'Kataron::Boundary') {
    bless +{ type => $type, vars => $vars, boundary => $boundary }, $class;
}
sub FETCH ($self) { $self->{value} }
sub STORE ($self, $value) {
    $self->{boundary}->check($self->{type}, $value, $self->{vars}, 'assignment');
    $self->{value} = $value;
}
1;
