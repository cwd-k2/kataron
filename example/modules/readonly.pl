package Example::ReadOnly;
use v5.40;
use Demo::Prices ();

# The contract allows keyed reads. A missing entry still needs a fallback.
my $prices = Demo::Prices->new;
my $known = $prices->{MUG};
my $unknown = $prices->{BOOK};
say $known // 'missing';
say $unknown // 'missing';
