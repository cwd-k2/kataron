package Kataron::Library;
use v5.40;
use Kataron::Registry ();
use Kataron::Compiler ();

# A library exports only explicitly selected types. The original predicate and
# constructor stay in the defining package, including their lexical environment.
sub import ($class) {
    my ($pkg, $file) = caller;
    no strict 'refs';
    for my $helper (qw(import type refine)) {
        die "Kataron: $pkg already defines $helper\n" if defined &{"$pkg\::$helper"};
    }
    *{"$pkg\::type"} = sub (@args) {
        Kataron::Registry::alias($pkg, @args);
    };
    *{"$pkg\::refine"} = sub ($name, $expr, $predicate) {
        Kataron::Registry::refine($pkg, $name, $expr, $predicate);
    };
    *{"$pkg\::import"} = sub ($library, @names) {
        my $target = caller;
        Kataron::Compiler::include_source($file);
        my $source = Kataron::Registry::types($pkg);
        for my $name (@names) {
            my $type = $source->{$name} // die "Kataron: no type $pkg\::$name\n";
            my $ctor = $type->[0] eq 'refined' && $type->[3] eq "$pkg\::$name"
                ? \&{"$pkg\::$name"} : undef;
            Kataron::Registry::register_type($target, $name, $type, $ctor);
        }
    };
}
1;
