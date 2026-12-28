use v5.40;

# The format fixes both the number and types of fields.
my $bytes = pack('C3', 65, 0, 42);
my ($tag, $size) = unpack('a1n', $bytes);
say "$tag $size";
my @bits = unpack('B8C', 'XY');
say "@bits";
