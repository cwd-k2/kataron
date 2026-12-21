use v5.40;
use Kataron -runtime;

BEGIN {
    newtype UserId => 'Int';
    data Lookup => Found => 'UserId', Missing => '()';
}

sub describe :T(Lookup -> Str) ($result) {
    match($result,
        Found   => sub ($id) { "user " . UserId::unwrap($id) },
        Missing => sub { "no user" },
    )
}

say describe(Found(UserId(42)));
say describe(Missing());
