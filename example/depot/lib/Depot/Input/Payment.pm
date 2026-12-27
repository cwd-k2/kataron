package Depot::Input::Payment;
use v5.40;
use Kataron;
use Depot::Input::Field;

# Share the reconciliation tool's column order. The journal's token
# limit includes the reserved prefix used to isolate transfer IDs.
sub decode($row: Str): Str {
    my @fields = split /\t/, $row, -1;
    die "expected transfer, order and amount\n" unless @fields == 3;
    my $transfer = Depot::Input::Field::token($fields[0]);
    my $request = Depot::Input::Field::token("bank-$transfer");
    my $order = Depot::Input::Field::token($fields[1]);
    my $amount = Depot::Input::Field::number($fields[2], 1, 999999999999);
    return "$request PAY $order $amount";
}

1;
