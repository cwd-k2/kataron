package Depot::Input::Field;
use v5.40;
use Kataron;

sub token($value: Str): Str {
    die "invalid identifier\n" unless $value =~ /\A[A-Za-z0-9][A-Za-z0-9_-]{0,39}\z/;
    return $value;
}

sub number($value: Str, $min: Int, $max: Int): Int {
    die "invalid integer\n" unless $value =~ /\A(?:0|[1-9][0-9]{0,11})\z/;
    my $n = int($value);
    die "number outside $min..$max\n" if $n < $min || $n > $max;
    return $n;
}

sub at($fields: ArrayRef<Str>, $pos: Int): Str {
    return $fields->[$pos] // die "missing field\n";
}

sub identifier($fields: ArrayRef<Str>, $pos: Int): Str {
    return token(at($fields, $pos));
}

sub arity($fields: ArrayRef<Str>, $size: Int): Int {
    die "wrong field count\n" unless scalar(@$fields) == $size;
    return $size;
}

sub price($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 1, 1000000);
}

sub weight($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 1, 25000);
}

sub count($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 0, 1000000);
}

sub qty($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 1, 1000000);
}

sub flag($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 0, 1);
}

sub days($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 1, 365);
}

sub discount($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 0, 30);
}

sub limit($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 0, 999999999999);
}

sub money($fields: ArrayRef<Str>, $pos: Int): Int {
    return number(at($fields, $pos), 1, 999999999999);
}

1;
