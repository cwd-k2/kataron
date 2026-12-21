package Kataron::Registry;
use v5.40;
use Kataron::Syntax ();

my %packages;
sub types ($pkg) { $packages{$pkg} //= {} }

sub register_type ($pkg, $name, $type, $constructor = undef) {
    my $types = types($pkg);
    die "Kataron: invalid type name $name\n"
        unless $name =~ /\A[A-Z][A-Za-z0-9_]*\z/
        && $name !~ /\A(?:Any|Never|Bool|Str|Int|Num|Void|Undef|HashRef|ArrayRef)\z/;
    no strict 'refs';
    my $full = "$pkg\::$name";
    die "Kataron: duplicate type or constructor $full\n"
        if exists $types->{$name} || ($constructor && defined &{$full});
    $types->{$name} = $type;
    *{$full} = $constructor if $constructor;
}

sub alias ($pkg, $head, @args) {
    die "Kataron: expected a type body\n" unless @args;
    my $expr = pop @args;
    my ($name, $params) = Kataron::Syntax::header($head, @args);
    my $body = Kataron::Syntax::value(types($pkg), $expr, $params);
    register_type($pkg, $name, Kataron::Template::define($params, $body));
}

sub refine ($pkg, $name, $expr, $predicate) {
    require Kataron::Runtime;
    my $base = Kataron::Runtime::type(types($pkg), $expr);
    die "Kataron: refine requires a scalar base and a predicate\n"
        unless $base->[0] =~ /\A(?:Int|Num|Bool|Str|refined)\z/ && ref($predicate) eq 'CODE';
    my $type = ['refined', $base, $predicate, "$pkg\::$name"];
    register_type($pkg, $name, $type, sub ($value) {
        Kataron::Runtime::check($type, $value, {}, $name);
        return $value;
    });
}
1;
