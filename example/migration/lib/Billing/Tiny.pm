package Billing::Tiny;
use v5.40;
use Kataron ':runtime';
use Billing::Charge qw(Charge);
use Types::Common::Numeric qw(PositiveInt PositiveOrZeroInt);
use Kataron::Adapter::TypeTiny qw(tiny_check);

def Positive: Type = Int { tiny_check(PositiveInt, $_) };
def Credit: Type = Int { tiny_check(PositiveOrZeroInt, $_) };
def Order: Type = +{ cents: Positive, units?: Positive, credit?: Credit };

sub total($order: Order): Charge {
    Billing::Charge::check_keys(keys %$order);
    return Billing::Charge::calculate($order->{cents}, $order->{units} // 1, $order->{credit} // 0);
}
1;
