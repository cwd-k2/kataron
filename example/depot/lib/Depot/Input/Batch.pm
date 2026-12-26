package Depot::Input::Batch;
use v5.40;
use Kataron;
use Depot::Input::Carrier;
use Depot::Input::Receiving;

sub read_lines($format: Str): ArrayRef<Str> {
    my $lines: ArrayRef<Str> = [];
    local $! = 0;
    while (my $line = <STDIN>) {
        die "batch exceeds 500 rows\n" if scalar(@$lines) >= 500;
        die "incomplete row\n" unless $line =~ /\n\z/;
        $line =~ s/\r?\n\z//;
        if ($format eq 'scanner') {
            push @$lines, Depot::Input::Carrier::decode($line);
        } elsif ($format eq 'receipts') {
            push @$lines, Depot::Input::Receiving::decode($line);
        } elsif ($format eq 'commands') {
            push @$lines, $line;
        } else {
            die "unknown input format\n";
        }
        $! = 0;
    }
    die "read failed: $!\n" if $!;
    die "empty batch\n" unless scalar(@$lines);
    return $lines;
}

1;
