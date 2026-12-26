package Depot::Report::Delivery;
use v5.40;
use Kataron;
use Depot::Model qw(Parcel State);
use Depot::Report::Table;

sub row[Pure]($id: Str, $parcel: Parcel): Str {
    return "$id\t$parcel->{carrier}\t$parcel->{order}\t$parcel->{status}\t$parcel->{attempts}";
}

sub manifest($s: State): Str {
    my $header = "tracking\tcarrier\torder\tstatus\tattempts";
    return Depot::Report::Table::render($header, $s->{parcels}, \&row);
}

sub exception[Pure]($id: Str, $parcel: Parcel): Str {
    return '' unless $parcel->{status} eq 'retry';
    my $action = $parcel->{attempts} >= 3 ? 'return' : 'retry';
    return "$id\t$parcel->{carrier}\t$parcel->{order}\t$action";
}

sub exceptions($s: State): Str {
    my $header = "tracking\tcarrier\torder\taction";
    return Depot::Report::Table::render($header, $s->{parcels}, \&exception);
}

1;
