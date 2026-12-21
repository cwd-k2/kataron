use v5.40;
use Kataron -check;
use Local::Rules ();
use Local::Settings qw(setting first);

my $port :T(Int) = setting('port');
my $host :T(Str) = setting('host');
my $backup :T(Int?) = first([8080, 8081]);
say "$host:$port";
say $backup;
