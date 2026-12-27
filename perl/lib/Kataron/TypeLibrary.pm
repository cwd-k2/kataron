package Kataron::TypeLibrary;
use v5.40;
use Kataron::Rules ();
use Kataron::Rules::Types::DSL ();

sub import ($class) {
    my $owner = caller;
    Kataron::Rules::Types::DSL::install($owner, 'operator', sub ($name, $kinds, $body) {
        return unless Kataron::Rules::_collecting();
        my $symbol = Kataron::Rules::Types::DSL::symbol($owner, $name);
        Kataron::Rules::Types::DSL::publish($symbol, $kinds, $body);
    });
}
1;
