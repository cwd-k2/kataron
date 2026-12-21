package Unit;
use v5.40;
BEGIN { main::trace("module.begin") }
UNITCHECK { main::trace("module.unit") }
CHECK { main::trace("module.check") }
INIT { main::trace("module.init") }
sub import { main::trace("module.import") }
1;
