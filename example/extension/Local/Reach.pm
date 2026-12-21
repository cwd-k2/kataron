package Local::Reach;
use v5.40;
use Kataron::Rules qw(fact rule goal);

fact Parse = edge(source, tree);
fact Resolve = edge(tree, index);
rule Direct = path(?x, ?y) where edge(?x, ?y);
rule Extend = path(?x, ?z) where path(?x, ?y), edge(?y, ?z);
goal path(source, index);
1;
