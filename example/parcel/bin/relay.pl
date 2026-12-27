use v5.36;
use ParcelDesk::Relay;
my $dir = $ENV{PARCEL_DIR} // die "set PARCEL_DIR\n";
my $endpoint = $ENV{PARCEL_WEBHOOK} // die "set PARCEL_WEBHOOK\n";
my $count = ParcelDesk::Relay::deliver($dir, $endpoint);
say "Delivered $count events";
