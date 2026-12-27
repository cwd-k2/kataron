package Local::Types;
use v5.40;
use Kataron::TypeLibrary;

operator 'item', [Seq, Index], sub ($xs, $i) {
    return $xs->at($i);
};

operator 'maybe_item', [Seq, Index], sub ($xs, $i) {
    return item($xs, $i)->nullable;
};
1;
