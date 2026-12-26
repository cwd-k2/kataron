# Shared by Magic fallback and the standalone Perl emitter.
package Kataron::Boundary::Value;
use v5.40;
use Scalar::Util qw(isdual looks_like_number);
use builtin qw(is_bool created_as_number);
no warnings "experimental::builtin";

sub category ($v) {
    return Kataron::Magic::_category($v) if defined &Kataron::Magic::_category;
    return 'Undef' unless defined $v;
    return 'Bool' if is_bool($v);
    # Generic identity is independent of coercibility at a numeric boundary.
    return ref($v) || (created_as_number($v) || isdual($v) ? 'Num' : 'Str');
}

sub primitive ($tag, $v) {
    return Kataron::Magic::_primitive($tag,$v) if defined &Kataron::Magic::_primitive;
    return 0 if ref $v || !defined $v;
    return 1 if $tag eq 'Str';
    return is_bool($v) if $tag eq 'Bool';
    return 0 unless isdual($v) || looks_like_number($v);
    return 1 if $tag eq 'Num';
    require POSIX;
    return POSIX::isfinite(0 + $v) && int($v) == $v;
}

1;
