package Typist::Runtime;
use v5.40;
use Scalar::Util qw(blessed looks_like_number);
use B ();
no warnings "experimental::builtin";

# Split only at the outer delimiter. Type parameters, callback signatures
# and records can all contain commas or arrows of their own.
sub parts ($s,$sep) {
    my (@out,$depth,$from);
    $depth = $from = 0;
    for (my $i = 0; $i < length $s; ++$i) {
        my $c = substr($s,$i,1);
        ++$depth if $c =~ /[\[\(\{]/;
        --$depth if $c =~ /[\]\)\}]/;
        die "Typist: unbalanced type\n" if $depth < 0;
        next if $depth || substr($s,$i,length $sep) ne $sep;
        push @out, substr($s,$from,$i-$from);
        $from = $i + length $sep;
        $i = $from-1;
    }
    die "Typist: unbalanced type\n" if $depth;
    push @out, substr($s,$from);
    return map { s/\A\s+|\s+\z//gr } @out;
}

sub type ($names,$s) {
    $s =~ s/\A\s+|\s+\z//g;
    my @members = parts($s,'|');
    return ['union',map { type($names,$_) } @members] if @members > 1;
    return ['union',type($names,$1),['Undef']] if $s =~ /\A(.+)\?\z/s;
    return [$1, type($names,$2)] if $s =~ /\A(ArrayRef|HashRef)\[(.+)\]\z/s;
    return ['CODE'] if $s =~ /\A\(.*->.*\)\z/s;
    if ($s =~ /\A\{(.*)\}\z/s) {
        my $inside=$1;
        my %fields;
        for my $f ($inside =~ /\S/ ? parts($inside,',') : ()) {
            my ($key,$opt,$t) = $f =~ /\A(\w+)(\?)?\s*=>\s*(.+)\z/s or die "Typist: invalid field $f\n";
            $fields{$key} = [$opt,type($names,$t)];
        }
        return ['record',\%fields];
    }
    return [$s] if $s =~ /\A(?:Bool|Int|Str|Num|Undef|Any|Never|Void)\z/;
    return $names->{$s} // die "Typist: unknown type $s\n";
}

sub matches ($t,$v,$vars) {
    my ($tag,$inner) = @$t;
    if ($tag eq 'refined') {
        return 0 unless matches($inner, $v, $vars);
        my $copy = $v;
        return !!$t->[2]->($copy);
    }
    return 1 if $tag eq 'Any';
    return !defined $v if $tag eq 'Undef';
    if ($tag eq 'var') {
        # Runtime generics preserve observable categories, not scalar provenance.
        my $cat = !defined($v) ? 'Undef' : ref($v) || (looks_like_number($v) ? 'Num' : 'Str');
        return ($vars->{$inner} //= $cat) eq $cat;
    }
    if ($tag eq 'union') {
        for my $member (@$t[1..$#$t]) {
            my %local = %$vars;
            if (matches($member,$v,\%local)) { %$vars = %local; return 1 }
        }
        return 0;
    }
    return 0 unless defined $v;
    return (blessed($v)//'') eq $inner if $tag eq 'named';
    return ref($v) eq 'CODE' if $tag eq 'CODE';
    if ($tag eq 'record') {
        return 0 unless ref($v) eq 'HASH';
        for my $k (keys %$inner) {
            my ($opt,$ty) = $inner->{$k}->@*;
            next if $opt && !exists $v->{$k};
            return 0 unless exists $v->{$k} && matches($ty,$v->{$k},$vars);
        }
        return 1;
    }
    if ($tag eq 'ArrayRef' || $tag eq 'HashRef') {
        return 0 unless ref($v) eq ($tag eq 'ArrayRef' ? 'ARRAY' : 'HASH');
        for ($tag eq 'ArrayRef' ? @$v : values %$v) { return 0 unless matches($inner,$_,$vars) }
        return 1;
    }
    return 0 if ref $v;
    return 1 if $tag eq 'Str';
    return builtin::is_bool($v) if $tag eq 'Bool';
    return looks_like_number($v) if $tag eq 'Num';
    return looks_like_number($v) && $v !~ /inf|nan/i && int($v)==$v if $tag eq 'Int';
    return 0;
}

sub check ($t,$v,$vars,$where) {
    my $label = $t->[0] eq 'refined' ? $t->[3] : $t->[0];
    die "Typist: $where expected $label\n" unless matches($t,$v,$vars);
}

sub attach ($names,$pkg,$ref,$kind,$sig) {
    if ($kind eq 'SCALAR') {
        tie $$ref, 'Typist::Runtime::Scalar', type($names,$sig);
        return;
    }
    my $name = B::svref_2object($ref)->GV->NAME;
    die "Typist: -runtime requires named functions\n" if $name eq '__ANON__';
    my %scope = %$names;
    if ($sig =~ s/\A\s*<([^>]+)>\s*//) {
        $scope{$_}=['var',$_] for parts($1,',');
    }
    $sig =~ s/\s*!\[[^\]]*\]\s*\z//;
    my @arrow = parts($sig,'->');
    die "Typist: invalid signature $sig\n" unless @arrow==2;
    my @args = length $arrow[0] ? map { type(\%scope,$_) } parts($arrow[0],',') : ();
    my $ret = type(\%scope,$arrow[1]);
    my $full = "$pkg\::$name";
    no strict 'refs';
    no warnings 'redefine';
    *{$full} = sub {
        my %bindings;
        die "Typist: too many arguments to $full\n" if @_ > @args;
        for my $i (0..$#_) {
            check($args[$i],$_[$i],\%bindings,"$full argument ".($i+1));
        }
        # The original Perl signature enforces required/default arguments.
        if (!defined wantarray) { $ref->(@_); return }
        if (wantarray) {
            my @values = $ref->(@_);
            return () if $ret->[0] eq 'Void';
            die "Typist: $full expected one result\n" unless @values==1;
            check($ret,$values[0],\%bindings,"$full return");
            return @values;
        }
        my $v=$ref->(@_);
        return undef if $ret->[0] eq 'Void';
        check($ret,$v,\%bindings,"$full return");
        return $v;
    };
}

package Typist::Runtime::Scalar;
sub TIESCALAR ($class,$type) { bless {type=>$type},$class }
sub FETCH ($self) { $self->{value} }
sub STORE ($self,$value) {
    Typist::Runtime::check($self->{type},$value,{},'assignment');
    $self->{value}=$value;
}
1;
