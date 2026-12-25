package Kataron::Runtime::Scalar;
use v5.40;
use Kataron::Boundary ();

sub TIESCALAR ($class,$type,$vars) { bless {type=>$type, vars=>$vars},$class }
sub FETCH ($self) { $self->{value} }
sub STORE ($self,$value) {
    Kataron::Boundary::check($self->{type},$value,$self->{vars},'assignment');
    $self->{value}=$value;
}
1;
