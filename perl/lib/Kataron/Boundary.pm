package Kataron::Boundary;
use v5.40;
# Standalone output includes the same modules in dependency order.
BEGIN {
    require Kataron::Contract unless defined &Kataron::Contract::valid;
    require Kataron::Boundary::Value unless defined &Kataron::Boundary::Value::primitive;
    require Kataron::Boundary::Matcher unless defined &Kataron::Boundary::Matcher::matches;
    our @ISA = ('Kataron::Boundary::Value');
}

sub matches ($class, $type, $value, $vars) {
    return Kataron::Boundary::Matcher::matches($class, $type, $value, $vars);
}

sub check ($class, $t,$v,$vars,$where) {
    my $label = Kataron::Contract::is_refined($t) ? Kataron::Contract::refined_label($t) : Kataron::Contract::kind($t);
    die "Kataron: $where expected $label\n" unless $class->matches($t,$v,$vars);
}

sub checked ($class, $type,$vars,$label,$value) {
    $class->check($type,$value,$vars,$label);
    return $value unless Kataron::Contract::is_code($type);
    my ($args,$result) = (Kataron::Contract::code_args($type), Kataron::Contract::code_result($type));
    return sub {
        my @actual = @_;
        die "Kataron: $label callback arity\n" unless @actual == @$args;
        my %call = %$vars;
        for my $i (0..$#actual) {
            $actual[$i] = $class->checked($args->[$i],\%call,"$label callback argument $i",$actual[$i]);
        }
        return $class->invoke($result,\%call,"$label callback result",sub { $value->(@actual) });
    };
}

sub invoke ($class, $type,$vars,$label,$body) {
    # Any admits every value, but still promises one item in list context.
    return $body->() if !defined(wantarray) || (!wantarray && Kataron::Contract::is_any($type));
    if (Kataron::Contract::is_void($type)) { $body->(); return }
    if (Kataron::Contract::is_tuple($type)) {
        die "Kataron: $label requires list context\n" unless wantarray;
        my @result = $body->();
        $class->check($type,\@result,$vars,$label);
        return @result;
    }
    if (wantarray) {
        my @result=$body->();
        die "Kataron: $label expected one result\n" unless @result == 1;
        return $class->checked($type,$vars,$label,$result[0]);
    }
    return $class->checked($type,$vars,$label,scalar $body->());
}

sub dispatch ($class, $value,%arms) {
    my ($tag,@payload)=ref($value) ? @$value : $class->unpack_variant($value);
    die "Kataron: missing arm $tag\n" unless $arms{$tag};
    return $arms{$tag}->(@payload);
}
sub validate ($class, $type,$ok,$err,$v) {
    return $class->matches($type,$v,+{}) ? $ok->($v) : $err->(bless [],'ValidationError');
}
1;
