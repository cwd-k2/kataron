package Kataron;
use v5.40;
our $VERSION = '0.200';
use Kataron::Compiler ();
my %packages;

sub import ($class, @opts) {
    my ($pkg, $file) = caller;
    my %opts = map { $_ => 1 } @opts;
    die "Kataron: unknown option $_\n" for grep { $_ ne '-check' && $_ ne '-runtime' } @opts;
    Kataron::Compiler::enable($file) if $opts{'-check'};
    require Kataron::Runtime if $opts{'-runtime'};
    # Command-line -MKataron=-check and a file's own use Kataron can target
    # the same package. Keep one set of hooks and add options monotonically.
    if (my $active = $packages{$pkg}) {
        $active->{$_} = 1 for keys %opts;
        return;
    }
    no strict 'refs';
    for my $helper (qw(type refine prove data match newtype)) {
        die "Kataron: $pkg already defines $helper\n" if defined &{"$pkg\::$helper"};
    }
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
    }
    require Kataron::Declarations;
    Kataron::Declarations::install($pkg, $types, \%opts);
}

1;
