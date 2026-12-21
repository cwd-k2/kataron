package Kataron::Data;
use v5.40;
use Kataron::Runtime ();
use Kataron::Registry ();
use Scalar::Util qw(blessed);
my %variants;

sub install ($pkg,$types,$head,@pairs) {
    my @words;
    push @words, shift @pairs while @pairs && $pairs[0] =~ /\A[a-z]/;
    my ($name, $params) = Kataron::Syntax::header($head, @words);
    die "Kataron: invalid data\n" unless $name =~ /\A[A-Z]\w*\z/ && @pairs && @pairs%2==0;
    my $class = "$pkg\::$name";
    my $body = @$params ? ['data', $class, [map { ['var', $_] } @$params]] : ['named',$class];
    Kataron::Registry::register_type($pkg, $name, Kataron::Template::define($params, $body));
    while (@pairs) {
        my ($tag,$expr)=splice @pairs,0,2;
        die "Kataron: invalid constructor $tag\n" unless $tag =~ /\A[A-Z]\w*\z/;
        my $ty = $expr eq '()' ? undef : Kataron::Syntax::value($types,$expr,$params);
        no strict 'refs';
        die "Kataron: duplicate constructor $tag\n" if defined &{"$pkg\::$tag"};
        $variants{$class}{$tag} = [$params, $ty];
        *{"$pkg\::$tag"} = sub (@values) {
            die "Kataron: wrong payload count for $tag\n" if @values != ($ty ? 1 : 0);
            Kataron::Runtime::check($ty,$values[0],{},$tag) if $ty;
            bless [$tag,@values],$class;
        };
    }
}

# Check only the selected variant. Its payload binds the outer call variables.
sub accepts ($class, $args, $value, $vars) {
    return 0 unless (blessed($value) // '') eq $class;
    my ($tag, @payload) = @$value;
    my $variant = $variants{$class}{$tag} // return 0;
    my ($params, $ty) = @$variant;
    return !@payload unless $ty;
    my $want = Kataron::Template::apply(['generic', $params, $ty], $args);
    return @payload == 1 && Kataron::Runtime::matches($want, $payload[0], $vars);
}

sub dispatch ($value,@pairs) {
    my $class=blessed($value);
    die "Kataron: expected tagged value\n" unless $class && $variants{$class};
    my %arms;
    while (@pairs) {
        my ($tag,$body)=splice @pairs,0,2;
        die "Kataron: invalid arm $tag\n" unless $variants{$class}{$tag} && !$arms{$tag} && ref($body) eq 'CODE';
        $arms{$tag}=$body;
    }
    die "Kataron: non-exhaustive match\n" if keys(%arms)!=keys(%{$variants{$class}});
    my ($tag,@payload)=@$value;
    $arms{$tag}->(@payload);
}
1;
