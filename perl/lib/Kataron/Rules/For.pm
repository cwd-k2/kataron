package Kataron::Rules::For;
use v5.40;
use Kataron::Rules ();
use Kataron::Rules::Types ();
use Kataron::Rules::Types::DSL ();

sub import ($class, $target) {
    my $owner = caller;
    die "expected a target package\n" unless defined($target) && !ref($target)
        && $target =~ /\A[A-Za-z_][A-Za-z_0-9]*(?:::[A-Za-z_][A-Za-z_0-9]*)*\z/;
    my %bound;
    Kataron::Rules::Types::DSL::install($owner, 'result', sub ($name, $inputs, @body) {
        return unless Kataron::Rules::_collecting();
        my $symbol = Kataron::Rules::Types::DSL::symbol($owner, $name);
        my $call = "${target}::$name";
        die "duplicate result for $call\n" if $bound{$name};
        if (@body == 1) {
            $inputs = Kataron::Rules::Types::_define($symbol, $inputs, $body[0]);
        } elsif (!@body) {
            ($symbol, $inputs) = Kataron::Rules::Types::DSL::resolve($inputs);
        } else {
            die "expected input kinds and a subroutine or a published operator\n";
        }
        Kataron::Rules::Types::_bind_positional($call, $symbol, $inputs);
        $bound{$name} = 1;
    });
}
1;
