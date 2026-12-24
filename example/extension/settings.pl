use v5.40;
use Kataron;
use Local::Settings qw(setting first);

my $port: Int = setting('port');
my $host: Str = setting('host');
my $backup: Int | Undef = first([8080, 8081]);
say "$host:$port";
say $backup;
