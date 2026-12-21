package Typist::Registry;
use v5.40;

my %packages;
sub types ($pkg) { $packages{$pkg} //= {} }

sub register_type ($pkg, $name, $type, $constructor = undef) {
    my $types = types($pkg);
    die "Typist: invalid type name $name\n"
        unless $name =~ /\A[A-Z][A-Za-z0-9_]*\z/
        && $name !~ /\A(?:Any|Never|Bool|Str|Int|Num|Void|Undef|HashRef|ArrayRef)\z/;
    no strict 'refs';
    my $full = "$pkg\::$name";
    die "Typist: duplicate type or constructor $full\n"
        if exists $types->{$name} || ($constructor && defined &{$full});
    $types->{$name} = $type;
    *{$full} = $constructor if $constructor;
}

sub alias ($pkg, $name, $expr) {
    require Typist::Runtime;
    register_type($pkg, $name, Typist::Runtime::type(types($pkg), $expr));
}

sub refine ($pkg, $name, $expr, $predicate) {
    require Typist::Runtime;
    my $base = Typist::Runtime::type(types($pkg), $expr);
    die "Typist: refine requires a scalar base and a predicate\n"
        unless $base->[0] =~ /\A(?:Int|Num|Bool|Str|refined)\z/ && ref($predicate) eq 'CODE';
    my $type = ['refined', $base, $predicate, "$pkg\::$name"];
    register_type($pkg, $name, $type, sub ($value) {
        Typist::Runtime::check($type, $value, {}, $name);
        return $value;
    });
}
1;
