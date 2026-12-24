package Kataron;
use v5.40;
our $VERSION = '0.206';
use Kataron::Compiler ();
use Kataron::Declarations ();
use Kataron::Attributes ();
my %packages;

sub import ($class, @opts) {
    my ($pkg, $file) = caller;
    my %opts = map { $_ => 1 } @opts;
    require Kataron::Keyword;
    Kataron::Keyword::enable(qw(type newtype data refine prove effect instance fact rule goal));
    die "Kataron: unknown option $_\n" for grep { $_ ne '-check' && $_ ne '-runtime' } @opts;
    Kataron::Compiler::enable($file) if $opts{'-check'};
    if ($opts{'-runtime'}) {
        require Kataron::Runtime;
        Kataron::Compiler::runtime($file);
        $^H{'Kataron/runtime'} = 1;
    }
    # Repeated imports share one set of hooks and may enable more checks.
    if (my $active = $packages{$pkg}) {
        $active->{$_} = 1 for keys %opts;
        return;
    }
    no strict 'refs';
    die "Kataron: $pkg already defines match\n" if defined &{"$pkg\::match"};
    *{"$pkg\::match"} = sub ($value,@arms) {
        require Kataron::Data;
        Kataron::Data::dispatch($value,@arms);
    };
    $packages{$pkg} = \%opts;
    Kataron::Attributes::install($pkg, \%opts);
}

sub _proof ($pkg) {
    die "Kataron: prove requires use Kataron -check during initial compilation\n"
        unless $packages{$pkg}{'-check'} && ${^GLOBAL_PHASE} eq 'START';
}

1;
