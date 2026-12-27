package Kataron::Operations;
use v5.40;
use Kataron::Rules::Types qw(operator Seq Index);

sub range ($xs, $offset, $count) {
    return $xs->drop($offset)->take($count);
}

sub replace ($xs, $offset, $count, $new) {
    my $left = $xs->take($offset);
    my $right = $xs->drop($offset)->drop($count);
    return $left->concat($new)->concat($right);
}

sub final_item ($xs) { $xs->at(-1) }
sub short_frame ($xs) { $xs->take(3) }
sub reversed ($xs) { $xs->reverse }
sub present ($xs) { $xs->map_defined }
sub optional ($xs) { $xs->map_nullable }

operator \&range,    Seq, Index, Index;
operator \&replace,  Seq, Index, Index, Seq;
operator \&final_item, Seq;
operator \&short_frame, Seq;
operator \&reversed, Seq;
operator \&present,  Seq;
operator \&optional, Seq;

sub fixed ($position, $width, $count) {
    return $position->add($width);
}

sub counted ($position, $density, $count) {
    return $position->add($count->ceil_div($density));
}

operator \&fixed,   Index, Index, Index;
operator \&counted, Index, Index, Index;
1;
