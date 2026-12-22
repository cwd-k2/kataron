package Kataron::Declarations;
use v5.40;
use Kataron::Registry ();

sub define ($pkg, $kind, @args) {
    return Kataron::Registry::alias($pkg, @args) if $kind eq 'type';
    return Kataron::Registry::refine($pkg, @args) if $kind eq 'refine';
    my $types = Kataron::Registry::types($pkg);
    if ($kind eq 'data') {
        require Kataron::Data;
        return Kataron::Data::install($pkg, $types, @args);
    }
    die "Kataron: unknown declaration $kind\n" unless $kind eq 'newtype';
    _newtype($pkg, $types, @args);
}

sub _newtype ($pkg, $types, $name, $expr) {
    no strict 'refs';
    die "Kataron: invalid constructor $name\n" unless $name =~ /\A[A-Z]\w*\z/;
    require Kataron::Runtime;
    my $base = Kataron::Runtime::type($types,$expr);
    my $class = "$pkg\::$name";
    die "Kataron: duplicate extractor $class\::unwrap\n" if defined &{"$class\::unwrap"};
    if ($base->[0] eq 'Int' || $base->[0] eq 'Str') {
        my $ctor = Kataron::Magic::_newtype($class, $base->[0]);
        Kataron::Registry::register_type($pkg, $name, ['named',$class,'scalar'], $ctor);
        *{"$class\::unwrap"} = Kataron::Magic::_newtype($class, 'unwrap');
        return;
    }
    Kataron::Registry::register_type($pkg, $name, ['named',$class], sub ($value) {
        Kataron::Runtime::check($base,$value,{},$class);
        bless \$value,$class;
    });
    *{"$class\::unwrap"} = sub ($value) {
        Kataron::Runtime::check(['named',$class],$value,{},"$class\::unwrap");
        $$value;
    };
}
1;
