package Kataron::Runtime::Boundary;
use v5.40;
use parent 'Kataron::Boundary';
use Kataron::Runtime::Variants ();

# Native value semantics are selected explicitly by the emitter. The
# portable boundary stays portable even when both are loaded together.
sub category ($class, $value) { Kataron::Magic::_category($value) }
sub primitive ($class, $tag, $value) { Kataron::Magic::_primitive($tag, $value) }
sub brand ($class, $value) { Kataron::Magic::_brand($value) }
sub unpack_variant ($class, $value) { Kataron::Runtime::Variants::unpack_variant($value) }
sub match_native ($type, $value, $vars) { __PACKAGE__->matches($type, $value, $vars) }
1;
