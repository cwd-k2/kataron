package Kataron::Runtime::Proof::Response;
use v5.40;
use JSON::PP ();

# Validate the whole response before any live CV can change. Type judgments
# belong to the checker. Here we check only the wire format and provenance.
sub _fields ($record, @keys) {
    return ref($record) eq 'HASH'
        && !grep { !defined || ref || !length } $record->@{@keys};
}

sub decode ($json) {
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

1;
