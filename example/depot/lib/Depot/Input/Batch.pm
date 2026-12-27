package Depot::Input::Batch;
use v5.40;
use Kataron;
use Depot::Input::Carrier;
use Depot::Input::Receiving;
use Depot::Input::Payment;
use Depot::Input::Field;
use Depot::Journal qw(Batch);

sub read_batch($format: Str, $revision: Str): Batch {
    my $require_new = $format eq 'payments' ? 1 : 0;
    die "payments require the reviewed revision\n" if $require_new && !length($revision);
    my $expected = length($revision) ? Depot::Input::Field::number($revision, 0, 10000) : undef;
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
        } elsif ($format eq 'payments') {
            push @$lines, Depot::Input::Payment::decode($line);
        } elsif ($format eq 'commands') {
            push @$lines, $line;
        } else {
            die "unknown input format\n";
        }
        $! = 0;
    }
    die "read failed: $!\n" if $!;
    die "empty batch\n" unless scalar(@$lines);
    return +{ lines => $lines, expected => $expected, require_new => $require_new };
}

1;
