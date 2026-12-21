package Example::Effects;
use v5.40;
use Kataron -check, -runtime;
use Local::Effects ();

BEGIN {
    prove '![Network] <: ![Audit, Network]';
    prove 'Cacheable(![Audit])';
}

sub apply :T(a, (a -> b !e) -> b !e) ($x, $f) {
    $f->($x)
}

sub local_only :T((-> a !e) -> a !e where Offline(!e)) ($f) {
    $f->()
}

sub remote :T(-> Int ![Audit, Network]) () {
    Service::lookup('remote')
}

sub keep :T({id: Int, ..r} -> {id: Int, ..r}) ($row) {
    $row
}

my %entry = (id => 1, title => 'Kataron');
my $row = keep(\%entry);
my $title :T(Str) = $row->{title};
say local_only(sub { apply(41, sub ($n) { $n + 1 }) });
