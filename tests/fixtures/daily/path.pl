use strict;
use warnings;
use File::Spec;

my $file = File::Spec->catfile('data', 'log.txt');
print "$file\n";
