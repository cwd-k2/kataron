package Kataron;
use v5.40;
our $VERSION = '0.208';
use XSLoader ();
XSLoader::load(__PACKAGE__, $VERSION);
sub import { die "Compile the source with kataron-check --native --run\n" }
1;
