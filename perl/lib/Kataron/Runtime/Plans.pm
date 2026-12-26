package Kataron::Runtime::Plans;
use v5.40;
use Exporter 'import';
our @EXPORT_OK = qw(plan guard);
use Kataron::Runtime::Optree ();
use Kataron::Runtime::Descriptor qw(native_type);

my (%plans, %guards);
sub guard_type ($id) { $guards{$id} // die "Kataron: missing scalar guard" }
sub plan ($id, @args) { $plans{$id} = \@args }
sub guard ($id,$type) { $guards{$id} = $type }
sub attach ($ref,$id) {
    my ($name,$params,@types) = @{delete($plans{$id}) // die "Kataron: missing CV plan"};
    my @native = map { native_type($_, scalar @$params) } @types;
    Kataron::Runtime::Optree::register($ref);
    die "Kataron: cannot install native contract for $name\n"
        unless Kataron::Magic::_prepare($ref,$name,$params,@native);
}

1;
