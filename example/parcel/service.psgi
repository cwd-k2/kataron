use v5.36;
use ParcelDesk::Feed;
my $dir = $ENV{PARCEL_DIR} // die "set PARCEL_DIR\n";
ParcelDesk::Feed::build($dir);
