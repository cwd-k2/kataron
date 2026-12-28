package Example::Callbacks;
use v5.40;
use Kataron;
use Kataron::Meta::Type qw(open_code);

# Building a closure is pure. Calling the closure writes to stdout.
def Logger = [IO](Str) -> Void;
sub logger[Pure]($prefix: Str): Logger {
    sub[IO]($line: Str): Void { say "$prefix$line"; return }
}

my $log: Logger = logger('info: ');
# An unknown signature cannot guarantee the effect or the result.
def UnknownCallback = open_code();
$log->('ready');
