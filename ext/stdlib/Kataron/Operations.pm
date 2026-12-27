package Kataron::Operations;
use v5.40;
use Kataron::TypeLibrary;

operator 'range', [Seq, Index, Index], sub ($xs, $offset, $count) {
    return $xs->drop($offset)->take($count);
};

operator 'replace', [Seq, Index, Index, Seq], sub ($xs, $offset, $count, $new) {
    my $left = $xs->take($offset);
    my $right = $xs->drop($offset)->drop($count);
    return $left->concat($new)->concat($right);
};

operator 'final_item',  [Seq], sub ($xs) { $xs->at(-1) };
operator 'short_frame', [Seq], sub ($xs) { $xs->take(3) };
operator 'reversed',    [Seq], sub ($xs) { $xs->reverse };
operator 'present',     [Seq], sub ($xs) { $xs->map_defined };
operator 'optional',    [Seq], sub ($xs) { $xs->map_nullable };

operator 'fixed', [Index, Index, Index], sub ($position, $width, $count) {
    return $position->add($width);
};

operator 'counted', [Index, Index, Index], sub ($position, $density, $count) {
    return $position->add($count->ceil_div($density));
};
1;
