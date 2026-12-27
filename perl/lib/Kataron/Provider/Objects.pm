package Kataron::Provider::Objects;
use v5.40;
use Kataron::Provider::Attributes ();
use Kataron::Provider::Moo ();
use Kataron::Provider::Mouse ();

# Existing generators can still opt into both frameworks with one use.
sub attribute_helper (@args) {
    return Kataron::Provider::Attributes::attribute_helper(@args);
}
1;
