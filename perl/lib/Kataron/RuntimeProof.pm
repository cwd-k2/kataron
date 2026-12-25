package Kataron::RuntimeProof;
use v5.40;
use B ();
use Cwd ();
use JSON::PP ();

# Validate the whole response before any live CV can change. Type judgments
# belong to the checker. Here we check only the wire format and provenance.
sub _fields ($record, @keys) {
    return ref($record) eq 'HASH'
        && !grep { !defined || ref || !length } $record->@{@keys};
}

sub _decode ($json) {
    my $doc = JSON::PP::decode_json($json);
    die "Kataron: invalid runtime proof response\n"
        unless ref($doc) eq 'HASH' && ($doc->{version} // '') eq '2' && ref($doc->{functions}) eq 'ARRAY';
    for my $proof ($doc->{functions}->@*) {
        die "Kataron: malformed function proof\n" unless _fields($proof, qw(function file shape));
        next unless exists $proof->{pads};
        my $pads = $proof->{pads};
        die "Kataron: malformed pad proof\n" unless ref($pads) eq 'ARRAY' && @$pads;
        for my $pad (@$pads) {
            die "Kataron: malformed pad proof\n" unless _fields($pad, qw(name start inferred))
                && $pad->{start} =~ /\A[0-9]+\z/ && exists $pad->{declared}
                && !ref($pad->{declared}) && !exists $pad->{slot};
        }
    }
    return $doc->{functions};
}

sub install ($json, $runtime) {
    my %paths;
    for my $proof (_decode($json)->@*) {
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
            next unless defined $pkg && Kataron::Runtime::owns_scalar_hook($pkg);
        }
        Kataron::Magic::_apply_proof($cv, $name, $shape, $pads);
    }
}
1;
