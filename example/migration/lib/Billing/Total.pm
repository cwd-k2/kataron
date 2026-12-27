package Billing::Total;
use v5.40;
use Kataron ':runtime';
use Billing::Charge qw(Charge);

# The application accepts decimal digits, including leading zeros.
def Positive: Type = Int { /\A[0-9]+\z/ && $_ > 0 };
def Credit: Type = Int { /\A-?[0-9]+\z/ && $_ >= 0 };
def Order: Type = +{ cents: Positive, units?: Positive, credit?: Credit };

sub total($order: Order): Charge {
    Billing::Charge::check_keys(keys %$order);
    return Billing::Charge::calculate($order->{cents}, $order->{units} // 1, $order->{credit} // 0);
}
1;
