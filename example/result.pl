use v5.40;
use Kataron;

package UserId {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub UserId($v: Int): UserId { bless +{value => $v}, 'UserId' }
package Found {
    def __PACKAGE__: Type { value: UserId }
    sub value($self): UserId { $self->{value} }
}
sub Found($v: UserId): Found { bless +{value => $v}, 'Found' }
package Missing {
    def __PACKAGE__: Type;
}
sub Missing(): Missing { bless +{}, 'Missing' }
def Lookup: Type = Found | Missing;

sub describe($result: Lookup): Str {
    if ($result isa 'Found') {
        return "user " . $result->value->unwrap;
    }
    return "no user";
}

say describe(Found(UserId(42)));
say describe(Missing());
