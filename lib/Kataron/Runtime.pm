package Kataron::Runtime;
use v5.40;
use Scalar::Util qw(blessed);
use B ();

use Kataron::Syntax ();
use Kataron::Keyword ();
sub type ($names, $s) { Kataron::Syntax::value($names, $s) }

use Kataron::Boundary ();
*matches = \&Kataron::Boundary::matches;
*check = \&Kataron::Boundary::check;
# Compile fixed-shape checks once. Keep the source descriptor for tied
# containers and for types with user predicates or transactional bindings.
sub _native_type ($t, $generic) {
    my ($tag,$inner) = @$t;
    return "#$inner" if $tag eq 'named' && $t->[2];
    return "\$$inner" if $tag eq 'var';
    return $tag if $tag =~ /\A(?:Any|Undef|Str|Int|Num|Bool|Void|Never|CODE)\z/;
    return [$tag,$t,_native_type($inner,$generic)] if $tag eq 'array';
    if ($tag eq 'record' && !defined $t->[2]) {
        my @fields;
        for my $key (sort keys %$inner) {
            my ($opt,$type) = $inner->{$key}->@*;
            push @fields, $key, $opt, _native_type($type,$generic);
        }
        return [$tag,$t,@fields];
    }
    if ($tag eq 'union' && !$generic) {
        return [$tag,$t,map { _native_type($_,0) } @$t[1..$#$t]];
    }
    return [$tag,$t,$t->[3]] if $tag eq 'refined';
    return [$tag,$t];
}

our ($parameters, $current);
sub attach ($names,$pkg,$ref,$kind,$sig) {
    if ($kind eq 'SCALAR') {
        my $type = Kataron::Syntax::value($names,$sig,$parameters // []);
        tie $$ref, 'Kataron::Runtime::Scalar', $type, $current // {};
        return;
    }
    my $name = B::svref_2object($ref)->GV->NAME;
    my ($args, $ret, $params) = Kataron::Syntax::signature($names, $sig);
    # A Perl forward declaration carries a static contract but no callable body.
    return if ref(B::svref_2object($ref)->ROOT) eq 'B::NULL';
    my $full = "$pkg\::$name";
    my @native = map { _native_type($_, scalar @$params) } $ret, @$args;
    return if Kataron::Magic::_prepare($ref, $full, $params, @native);
    die "Kataron: unsupported anonymous runtime contract\n" if $name eq '__ANON__';
    no strict 'refs';
    no warnings 'redefine';
    *{$full} = sub {
        my %bindings;
        local $parameters = $params;
        local $current = \%bindings;
        die "Kataron: too many arguments to $full\n" if @_ > @$args;
        for my $i (0..$#_) {
            check($args->[$i],$_[$i],\%bindings,"$full argument ".($i+1));
        }
        # The original Perl signature enforces required/default arguments.
        if (!defined wantarray) { $ref->(@_); return }
        if (wantarray) {
            my @values = $ref->(@_);
            return () if $ret->[0] eq 'Void';
            die "Kataron: $full expected one result\n" unless @values==1;
            check($ret,$values[0],\%bindings,"$full return");
            return @values;
        }
        my $v=$ref->(@_);
        return undef if $ret->[0] eq 'Void';
        check($ret,$v,\%bindings,"$full return");
        return $v;
    };
}

package Kataron::Runtime::Scalar;
sub TIESCALAR ($class,$type,$vars) { bless {type=>$type, vars=>$vars},$class }
sub FETCH ($self) { $self->{value} }
sub STORE ($self,$value) {
    Kataron::Runtime::check($self->{type},$value,$self->{vars},'assignment');
    $self->{value}=$value;
}
1;
