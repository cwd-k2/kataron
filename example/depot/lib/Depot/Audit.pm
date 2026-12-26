package Depot::Audit;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Audit::Accounts;
use Depot::Audit::Inventory;
use Depot::Audit::Sales;

sub verify($s: State): Str {
    my $items = Depot::Audit::Inventory::verify($s);
    my $orders = Depot::Audit::Sales::verify($s);
    my $accounts = Depot::Audit::Accounts::receivables($s);
    my $vendors = Depot::Audit::Accounts::payables($s);
    return "ok items=$items orders=$orders customers=$accounts vendors=$vendors";
}

1;
