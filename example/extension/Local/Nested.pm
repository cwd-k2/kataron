package Local::Nested;
use v5.40;

sub first_leaf ($tree) {
    while (ref($tree) eq 'ARRAY') { $tree = $tree->[0] }
    return $tree;
}
1;
