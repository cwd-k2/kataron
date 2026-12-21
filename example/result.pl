use v5.40;
use Typist -runtime;

BEGIN {
    newtype UserId => 'Int';
    datatype Lookup => Found => 'UserId', Missing => '()';
}

sub describe :Sig(Lookup -> Str) ($result) {
    match($result,
        Found   => sub ($id) { "user " . UserId::coerce($id) },
        Missing => sub { "no user" },
    )
}

say describe(Found(UserId(42)));
say describe(Missing());
