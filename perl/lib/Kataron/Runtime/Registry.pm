package Kataron::Runtime::Registry;
use v5.40;
use Scalar::Util qw(weaken);
use Hash::Util::FieldHash qw(fieldhash);

# Persistent state belongs to this interpreter. Installed subs live in
# their package stashes. Replacing a sub must not keep its old CV alive.
sub new ($class) {
    fieldhash my %names;
    return bless +{hooks => +{}, constructors => +{}, names => \%names}, $class;
}
sub instance () { state $self = __PACKAGE__->new; return $self }

sub remember_hook ($self, $name, $hook, $exclusive) {
    my $entry = $self->{hooks}{$name} = +{ code => $hook, exclusive => $exclusive };
    weaken($entry->{code});
}
sub installed ($self, $name, $hook) {
    my $entry = $self->{hooks}{$name};
    return $entry && $entry->{code} && $hook && $entry->{code} == $hook;
}
sub owns ($self, $name, $hook) {
    return $self->installed($name, $hook) && $self->{hooks}{$name}{exclusive};
}
sub remember_constructor ($self, $name, $unwrap) {
    $self->{constructors}{$name} = $unwrap;
    weaken($self->{constructors}{$name});
}
sub constructor ($self, $name) { $self->{constructors}{$name} }
sub register_name ($self, $ref, $name) { $self->{names}{$ref} = $name }
sub names ($self) {
    my %live = map { $_ => 1 } values $self->{names}->%*;
    return sort keys %live;
}
1;
