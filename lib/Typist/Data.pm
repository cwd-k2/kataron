package Typist::Data;
use v5.40;
use Typist::Runtime ();
use Typist::Registry ();
use Scalar::Util qw(blessed);
my %variants;

sub install ($pkg,$types,$name,@pairs) {
    die "Typist: invalid data\n" unless $name =~ /\A[A-Z]\w*\z/ && @pairs && @pairs%2==0;
    my $class = "$pkg\::$name";
    Typist::Registry::register_type($pkg, $name, ['named',$class]);
    while (@pairs) {
        my ($tag,$expr)=splice @pairs,0,2;
        die "Typist: invalid constructor $tag\n" unless $tag =~ /\A[A-Z]\w*\z/;
        my $ty = $expr eq '()' ? undef : Typist::Runtime::type($types,$expr);
        no strict 'refs';
        die "Typist: duplicate constructor $tag\n" if defined &{"$pkg\::$tag"};
        $variants{$class}{$tag}=1;
        *{"$pkg\::$tag"} = sub (@values) {
            die "Typist: wrong payload count for $tag\n" if @values != ($ty ? 1 : 0);
            Typist::Runtime::check($ty,$values[0],{},$tag) if $ty;
            bless [$tag,@values],$class;
        };
    }
}

sub dispatch ($value,@pairs) {
    my $class=blessed($value);
    die "Typist: expected tagged value\n" unless $class && $variants{$class};
    my %arms;
    while (@pairs) {
        my ($tag,$body)=splice @pairs,0,2;
        die "Typist: invalid arm $tag\n" unless $variants{$class}{$tag} && !$arms{$tag} && ref($body) eq 'CODE';
        $arms{$tag}=$body;
    }
    die "Typist: non-exhaustive match\n" if keys(%arms)!=keys(%{$variants{$class}});
    my ($tag,@payload)=@$value;
    $arms{$tag}->(@payload);
}
1;
