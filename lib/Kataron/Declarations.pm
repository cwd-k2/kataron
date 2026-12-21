package Kataron::Declarations;
use v5.40;
use Kataron::Registry ();

sub install ($pkg, $types, $opts) {
    no strict 'refs';
    *{"$pkg\::type"} = sub (@args) {
        Kataron::Registry::alias($pkg, @args);
    };
    *{"$pkg\::refine"} = sub ($name, $expr, $predicate) {
        Kataron::Registry::refine($pkg, $name, $expr, $predicate);
    };
    *{"$pkg\::prove"} = sub ($proposition) {
        die "Kataron: prove requires use Kataron -check and BEGIN\n"
            unless $opts->{'-check'} && ${^GLOBAL_PHASE} eq 'START';
    };
    *{"$pkg\::data"} = sub ($name,@pairs) {
        require Kataron::Data;
        Kataron::Data::install($pkg,$types,$name,@pairs);
    };
    *{"$pkg\::match"} = sub ($value,@arms) {
        require Kataron::Data;
        Kataron::Data::dispatch($value,@arms);
    };
    *{"$pkg\::newtype"} = sub ($name, $expr) {
        die "Kataron: invalid constructor $name\n" unless $name =~ /\A[A-Z]\w*\z/;
        require Kataron::Runtime;
        my $base = Kataron::Runtime::type($types,$expr);
        my $class = "$pkg\::$name";
        die "Kataron: duplicate extractor $class\::unwrap\n" if defined &{"$class\::unwrap"};
        Kataron::Registry::register_type($pkg, $name, ['named',$class], sub ($value) {
            Kataron::Runtime::check($base,$value,{},$class);
            bless \$value,$class;
        });
        *{"$class\::unwrap"} = sub ($value) {
            Kataron::Runtime::check(['named',$class],$value,{},"$class\::unwrap");
            $$value;
        };
    };
}
1;
