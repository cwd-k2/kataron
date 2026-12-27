package PNGHeader;
use v5.36;

# Inspect just the PNG signature and first chunk. Never allocate a pixel buffer.
sub inspect($path) {
    return 'not-file' unless -f $path;
    open my $in, '<:raw', $path or return 'open-error';
    my $header = '';
    while (length($header) < 33) {
        my $offset = length($header);
        my $n = read($in, $header, 33 - $offset, $offset);
        return 'read-error' unless defined $n;
        last if $n == 0;
    }
    close $in or return 'read-error';
    return 'short' unless length($header) == 33;

    my ($magic, $size, $kind, $width, $height, $bits, $color, $compression, $filter, $interlace)
        = unpack('a8 N a4 N2 C5', $header);
    return 'signature' unless $magic eq "\x89PNG\r\n\x1a\n";
    return 'ihdr' unless $kind eq 'IHDR' && $size == 13;
    return 'dimensions' if $width < 1 || $height < 1 || $width > 2147483647 || $height > 2147483647;
    return 'method' if $compression != 0 || $filter != 0 || $interlace > 1;
    return 'color' unless $color == 0 || $color == 2 || $color == 3 || $color == 4 || $color == 6;
    return 'depth' unless $bits == 8
        || ($bits == 16 && $color != 3)
        || (($color == 0 || $color == 3) && ($bits == 1 || $bits == 2 || $bits == 4));
    return +{ width => $width, height => $height };
}

1;
