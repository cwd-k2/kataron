package Depot::Report;
use v5.40;
use Kataron;
use Depot::Audit;
use Depot::Finance::Balance;
use Depot::Index;
use Depot::Input::Field;
use Depot::Report::Accounts;
use Depot::Report::Budget;
use Depot::Report::Delivery;
use Depot::Report::Invoice;
use Depot::Report::Orders;
use Depot::Report::Returns;
use Depot::Report::Stock;
use Depot::Report::Supply;

use Depot::Journal qw(Journal);

sub show($journal: Journal, $name: Str, $key: Str): Str {
    my $state = $journal->{state};
    if ($name eq 'receivables') {
        my $revision = Depot::Input::Field::number($key, 0, 10000);
        Depot::Journal::at_revision($journal, $revision);
        return Depot::Report::Accounts::receivables($state);
    }
    if ($name eq 'budget') {
        my $yen = Depot::Input::Field::number($key, 0, 999999999999);
        return Depot::Report::Budget::preview($state, $yen);
    }
    if ($name eq 'invoice' || $name eq 'receipt') {
        Depot::Input::Field::token($key);
        return Depot::Report::Invoice::render($state, $key) if $name eq 'invoice';
        my $reply = Depot::Index::fetch($journal->{receipts}, $key);
        return "$reply\n";
    }
    die "unexpected report argument\n" if length($key);
    return "$journal->{revision}\n" if $name eq 'revision';
    return Depot::Audit::verify($state) . "\n" if $name eq 'audit';
    return Depot::Finance::Balance::statement($state) . "\n" if $name eq 'finance';
    return Depot::Report::Stock::inventory($state) if $name eq 'stock';
    return Depot::Report::Stock::plan($state) if $name eq 'restock';
    return Depot::Report::Orders::list_orders($state) if $name eq 'orders';
    return Depot::Report::Orders::queue($state) if $name eq 'queue';
    return Depot::Report::Supply::purchases($state) if $name eq 'purchases';
    return Depot::Report::Supply::vendors($state) if $name eq 'vendors';
    return Depot::Report::Accounts::customers($state) if $name eq 'customers';
    return Depot::Report::Accounts::outstanding($state) if $name eq 'balances';
    return Depot::Report::Delivery::manifest($state) if $name eq 'manifest';
    return Depot::Report::Delivery::exceptions($state) if $name eq 'exceptions';
    return Depot::Report::Returns::credits($state) if $name eq 'credits';
    return Depot::Report::Returns::inspection($state) if $name eq 'inspection';
    die "unknown report: $name\n";
}

1;
