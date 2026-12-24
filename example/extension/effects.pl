package Example::Effects;
use v5.40;
use Kataron;

def Network: Effect = axiom();
def Audit: Effect = axiom();
def allowed: IsSubset<Network, Audit | Network> = auto_prove();
def cache: Cacheable<Audit> = auto_prove();

sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B {
    $f->($x)
}

sub local_only<A: Type, E: Effect>[E]($f: [E]() -> A): A where Offline<E> {
    $f->()
}

sub remote[Audit | Network](): Int {
    Service::lookup('remote')
}

sub keep<R: Row>[Pure]($row: +{ id: Int, ..R }): +{ id: Int, ..R } {
    $row
}

my %entry = (id => 1, title => 'Kataron');
my $row = keep(\%entry);
my $title: Str = $row->{title};
say local_only(sub { apply(41, sub ($n) { $n + 1 }) });
