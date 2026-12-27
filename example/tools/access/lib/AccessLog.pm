package AccessLog;
use v5.36;

# Only project the response fields. Plack can log raw double quotes in
# the user agent, so treat a quoted trailing header block as opaque.
sub parse($line) {
    return undef unless $line =~ /\A\S+ \S+ \S+ \[[^\]]+\] "(?:[^"\\]|\\.)*" ([1-5][0-9]{2}) (-|[0-9]{1,12})(?: "[^\r\n]*")?\r?\n?\z/;
    my ($status, $size) = ($1, $2);
    return +{ status => $status, bytes => $size eq '-' ? undef : int($size) };
}

1;
