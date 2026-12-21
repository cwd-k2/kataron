use v5.40;
use Typist -check;
use Local::Rules ();
use Local::Settings qw(setting first);

my $port :Sig(Int) = setting('port');
my $host :Sig(Str) = setting('host');
my $backup :Sig(Int?) = first([8080, 8081]);
say "$host:$port";
say $backup;
