package Kataron::Runtime::Proof;
use v5.40;
use B ();
use Cwd ();
use Kataron::Runtime::Proof::Response ();

sub install ($json, $runtime) {
    my %paths;
    for my $proof (Kataron::Runtime::Proof::Response::decode($json)->@*) {
        my ($name, $file, $shape, $pads) = $proof->@{qw(function file shape pads)};
        no strict 'refs';
        my $cv = *{$name}{CODE} // next;
        next unless Kataron::Magic::native($cv);
        my $source = B::svref_2object($cv)->FILE;
        next unless $runtime->{$source};
        my $actual = $paths{$source} //= Cwd::abs_path($source);
        my $expected = $paths{$file} //= Cwd::abs_path($file);
        next unless defined $actual && defined $expected && $actual eq $expected;
        if ($pads) {
            my ($pkg) = $name =~ /^(.*)::/;
            next unless defined $pkg && Kataron::Runtime::Attributes::owns_scalar_hook($pkg);
        }
        Kataron::Magic::_apply_proof($cv, $name, $shape, $pads);
    }
}
1;
