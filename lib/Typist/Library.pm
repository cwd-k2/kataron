package Typist::Library;
use v5.40;
use Typist::Registry ();
use Typist ();

# A library exports only explicitly selected types. The original predicate and
# constructor stay in the defining package, including their lexical environment.
sub import ($class) {
    my ($pkg, $file) = caller;
    no strict 'refs';
    for my $helper (qw(import type refine)) {
        die "Typist: $pkg already defines $helper\n" if defined &{"$pkg\::$helper"};
    }
    *{"$pkg\::type"} = sub ($name, $expr) {
        Typist::Registry::alias($pkg, $name, $expr);
    };
    *{"$pkg\::refine"} = sub ($name, $expr, $predicate) {
        Typist::Registry::refine($pkg, $name, $expr, $predicate);
    };
    *{"$pkg\::import"} = sub ($library, @names) {
        my $target = caller;
        Typist::_dependency($file);
        my $source = Typist::Registry::types($pkg);
        for my $name (@names) {
            my $type = $source->{$name} // die "Typist: no type $pkg\::$name\n";
            my $ctor = $type->[0] eq 'refined' && $type->[3] eq "$pkg\::$name"
                ? \&{"$pkg\::$name"} : undef;
            Typist::Registry::register_type($target, $name, $type, $ctor);
        }
    };
}
1;
