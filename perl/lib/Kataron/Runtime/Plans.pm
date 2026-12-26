package Kataron::Runtime::Plans;
use v5.40;
use Exporter 'import';
use Kataron::Runtime::Optree ();
use Kataron::Runtime::Descriptor qw(native_type);
use Kataron::Runtime::Registry ();
our @EXPORT_OK = qw(plan);

# The BEGIN and its code attribute run in the same compilation scope.
# A failed compilation unwinds pending plans with that scope.
sub plan ($id, @args) {
    die "Kataron: duplicate CV plan\n" if exists $^H{"Kataron/plan/$id"};
    $^H{"Kataron/plan/$id"} = \@args;
}
sub attach ($ref, $id) {
    my $plan = delete $^H{"Kataron/plan/$id"} // die "Kataron: missing CV plan";
    my ($name, $params, @types) = @$plan;
    my $registry = Kataron::Runtime::Registry::instance();
    my @native = map { native_type($_, scalar @$params, $registry) } @types;
    die "Kataron: cannot install native contract for $name\n"
        unless Kataron::Magic::_prepare($ref, $name, $params, @native);
    Kataron::Runtime::Optree::register($ref);
}
1;
