package Kataron::Provider::Moo;
use v5.40;
use Kataron::Provider::Attributes ();
use Kataron::Rules qw(add_fact);

UNITCHECK {
    add_fact 'object/framework/Moo', [object_framework => 'Moo'];
}
1;
