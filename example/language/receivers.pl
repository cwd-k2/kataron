use v5.40;
use Kataron;

package Demo::User {
    def __PACKAGE__: Type { id: Int }
    sub new($class, $id: Int): __CLASS__ { bless +{ id => $id }, $class }
    sub id($self): Int { $self->{id} }
    sub as_user($self): __PACKAGE__ { bless +{ id => $self->{id} }, __PACKAGE__ }
}

package Demo::Admin;
use parent -norequire, 'Demo::User';

package Example::Receivers;
my $admin = Demo::Admin->new(42);
my $user = $admin->as_user;
say ref($admin);
say ref($user);
say $user->id;
