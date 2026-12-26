package Kataron;
use v5.40;
our $VERSION = '0.1.0';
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

# A single same-name constructor has an unambiguous payload even when
# checking is off. Install it in the declaring package, including in BEGIN.
sub _extractor ($pkg, $tag) {
    no strict 'refs';
    my $class = join '::', $pkg, $tag;
    *{"$class\::unwrap"} = sub ($value) {
        my $actual = ref $value;
        die "Kataron: invalid $tag constructor\n"
            unless ($actual eq $class || "main::$actual" eq $class)
                && @$value == 2 && $value->[0] eq $tag;
        return $value->[1];
    };
}

sub _match {
    require Kataron::Boundary;
    return Kataron::Boundary->dispatch(@_);
}

sub _unresolved ($name) {
    die "Kataron: $name requires resolved types (use :runtime or kataron run)\n";
}
1;
