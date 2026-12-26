package Kataron::Boundary;
use v5.40;
# Standalone output includes the same modules in dependency order.
BEGIN { require Kataron::Boundary::Matcher unless defined &Kataron::Boundary::Matcher::matches }

sub matches ($type, $value, $vars) {
    return Kataron::Boundary::Matcher::matches($type, $value, $vars);
}

sub check ($t,$v,$vars,$where) {
    my $label = $t->[0] eq 'refined' ? $t->[3] : $t->[0];
    die "Kataron: $where expected $label\n" unless matches($t,$v,$vars);
}

sub checked ($type,$vars,$label,$value) {
    check($type,$value,$vars,$label);
    return $value unless $type->[0] eq 'CODE' && defined $type->[1];
    my ($args,$result) = @$type[1,2];
    return sub {
        my @actual = @_;
        die "Kataron: $label callback arity\n" unless @actual == @$args;
        my %call = %$vars;
        for my $i (0..$#actual) {
            $actual[$i] = checked($args->[$i],\%call,"$label callback argument $i",$actual[$i]);
        }
        return invoke($result,\%call,"$label callback result",sub { $value->(@actual) });
    };
}

sub invoke ($type,$vars,$label,$body) {
    return $body->() if !defined(wantarray) || $type->[0] eq 'Any';
    if ($type->[0] eq 'Void') { $body->(); return }
    if ($type->[0] eq 'tuple') {
        die "Kataron: $label requires list context\n" unless wantarray;
        my @result = $body->();
        check($type,\@result,$vars,$label);
        return @result;
    }
    if (wantarray) {
        my @result=$body->();
        die "Kataron: $label expected one result\n" unless @result == 1;
        return checked($type,$vars,$label,$result[0]);
    }
    return checked($type,$vars,$label,scalar $body->());
}

sub dispatch ($value,%arms) {
    my ($tag,@payload)=ref($value) ? @$value : Kataron::Runtime::unpack_variant($value);
    die "Kataron: missing arm $tag\n" unless $arms{$tag};
    return $arms{$tag}->(@payload);
}
sub validate ($type,$ok,$err,$v) {
    return matches($type,$v,+{}) ? $ok->($v) : $err->(bless [],'ValidationError');
}
1;
