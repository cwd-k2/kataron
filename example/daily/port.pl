use Kataron;

sub parse_port($arg: Str): Int {
    die "bad port\n" unless $arg =~ /^\d+$/ && $arg <= 65535;
    return int($arg);
}

my $port: Int = parse_port(shift @ARGV // '8080');
say $port + 1;
