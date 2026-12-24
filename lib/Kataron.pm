package Kataron;
use v5.40;
our $VERSION = '0.209';
use XSLoader ();
XSLoader::load(__PACKAGE__, $VERSION);

sub import ($class, @flags) {
    require feature;
    feature->import(qw(signatures say));
    if (@flags) {
        require Kataron::Checked;
        return if Kataron::Checked::enable([caller], @flags);
    }
    $^H{'Kataron/syntax'} = 1;
}
sub unimport { delete $^H{'Kataron/syntax'} }

sub _match {
    require Kataron::Boundary;
    goto &Kataron::Boundary::dispatch;
}

sub _unresolved ($name) {
    die "Kataron: $name requires resolved types (use :runtime or kataron-check --run)\n";
}
1;
