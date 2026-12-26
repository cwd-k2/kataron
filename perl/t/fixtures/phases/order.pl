use v5.40;
sub trace ($name) { say "$name ${^GLOBAL_PHASE}" }
BEGIN { trace('main.begin') }
CHECK { trace('first.check') }
INIT { trace('first.init') }
use Unit;
BEGIN { trace('main.after') }
UNITCHECK { trace('main.unit') }
CHECK { trace('last.check') }
INIT { trace('last.init') }
trace('main.run');
eval q{ BEGIN { trace('eval.begin') } UNITCHECK { trace('eval.unit') } 1; } or die $@;
END { trace('main.end') }
