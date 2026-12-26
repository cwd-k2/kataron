package Kataron::Dev::IO;
use v5.36;
use Exporter 'import';
use JSON::PP;
our @EXPORT_OK = qw(read_file write_file capture checked same json);
my $codec = JSON::PP->new->utf8->canonical->allow_nonref;
sub json ($value) { $codec->encode($value) }
sub same ($left, $right, $label) {
    my ($got, $want) = map { json($_) } ($left, $right);
    die "$label: expected $want, got $got\n" if $want ne $got;
}
sub read_file ($path) {
    open my $fh, '<:raw', $path or die "$path: $!";
    local $/;
    return scalar <$fh>;
}
sub write_file ($path, $data) {
    open my $fh, '>:raw', $path or die "$path: $!";
    print {$fh} $data or die "$path: $!";
    close $fh or die "$path: $!";
}
sub checked (@args) {
    system(@args) == 0 or die "@args failed ($?)\n";
}
sub capture (@args) {
    open my $fh, '-|', @args or die "$args[0]: $!";
    binmode $fh;
    local $/;
    my $data = <$fh>;
    close $fh or die "@args failed ($?)\n";
    return $data;
}
1;
