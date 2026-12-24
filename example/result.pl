use v5.40;
use Kataron;

data UserId = UserId(Int);
data Lookup = Found(UserId) | Missing;

sub describe[Pure]($result: Lookup): Str {
    match($result,
        Found => sub ($id) {
            match($id, UserId => sub ($n) { "user $n" })
        },
        Missing => sub { "no user" },
    )
}

say describe(Found(UserId(42)));
say describe(Missing());
