package Local::Settings;
use v5.40;
use Exporter 'import';
our @EXPORT_OK = qw(setting first);

sub setting ($key) { $key eq 'port' ? 8080 : 'localhost' }
sub first ($items) { $items->[0] }
1;
