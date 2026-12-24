package NetworkTypes;
use v5.40;
use Kataron;
use Exporter 'import';

our @EXPORT_OK = qw(Port SystemPort MaybePort);
def IsPort($n: Int): Prop = 1 <= $n && $n <= 65535;
def Port: Type = Int { IsPort($_) };
def SystemPort: Type = Port { $_ < 1024 };
def MaybePort: Type = Port | Undef;
sub check_port($n: Port): Port { $n }
1;
