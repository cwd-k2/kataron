use strict;
use warnings;
use DBI;
my $dbh = DBI->connect('dbi:Sponge:', '', '', +{RaiseError => 1, PrintError => 0});
die "connect failed" unless defined $dbh;
my $amount = $dbh->selectrow_array("select amount", +{rows => [[1800]]});
my @row = $dbh->selectrow_array("select sku, amount", +{rows => [['MUG', 1800]]});
my ($sku, $cost) = $dbh->selectrow_array("select sku, amount", +{rows => [['MUG', 1800]]});
my $first = $row[0];
if (defined $amount) {
    my $present = $amount;
    print "$sku $cost $first $present\n";
}
