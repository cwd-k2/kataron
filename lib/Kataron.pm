package Kataron;
use v5.40;
our $VERSION = '0.205';
use Kataron::Compiler ();
use Kataron::Declarations ();
my (%packages, %scalar_hooks);

# Bypassing attributes::import must not suppress another attribute handler.
sub _owns_scalar_hook ($pkg) {
    no strict 'refs';
    my $hook = *{"${pkg}::MODIFY_SCALAR_ATTRIBUTES"}{CODE} // return;
    return $scalar_hooks{$pkg} && $scalar_hooks{$pkg} == $hook;
}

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
    # Command-line -MKataron=-check and a file's own use Kataron can target
    # the same package. Keep one set of hooks and add options monotonically.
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
    require Kataron::Registry;
    my $types = Kataron::Registry::types($pkg);
    for my $kind (qw(CODE SCALAR)) {
        my $hook = $pkg . '::MODIFY_' . $kind . '_ATTRIBUTES';
        my $previous = *{$hook}{CODE};
        no warnings 'redefine';
        *{$hook} = sub ($target, $ref, @attrs) {
            die "Kataron: duplicate :T attribute\n" if (grep { /\AT\(/ } @attrs) > 1;
            my @rest;
            for my $a (@attrs) {
                if ($a =~ /\AT\((.+)\)\z/s) {
                    Kataron::Runtime::attach($types,$target,$ref,$kind,$1) if $opts{'-runtime'};
                } else { push @rest, $a }
            }
            return $previous && @rest ? $previous->($target,$ref,@rest) : @rest;
        };
        $scalar_hooks{$pkg} = *{$hook}{CODE} if $kind eq 'SCALAR' && !$previous;
    }
}

sub _proof ($pkg) {
    die "Kataron: prove requires use Kataron -check during initial compilation\n"
        unless $packages{$pkg}{'-check'} && ${^GLOBAL_PHASE} eq 'START';
}

1;
