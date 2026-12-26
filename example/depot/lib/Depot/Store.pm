package Depot::Store;
use v5.40;
use Kataron;
use Depot::Audit;

use Depot::Journal qw(Journal);

sub initialize($dir: Str): Str {
    open my $lock, '>>', "$dir/write.lock" or die "open lock: $!\n";
    flock($lock, 2) or die "lock: $!\n";
    my $path = "$dir/ledger";
    die "already initialized\n" if -e $path;
    my $journal = Depot::Journal::empty();
    publish($path, $journal->{history});
    return "initialized";
}

sub load($dir: Str): Journal {
    open my $in, '<:raw', "$dir/ledger" or die "open ledger: $!\n";
    my $journal = Depot::Journal::empty();
    my $header = <$in> // die "missing header\n";
    die "wrong journal version\n" unless $header eq $journal->{history};
    local $! = 0;
    while (my $row = <$in>) {
        die "malformed ledger row\n" unless $row =~ /\A([1-9][0-9]*) (.+)\n\z/;
        my $seq = $1;
        my $command = $2;
        my $next = $journal->{revision} + 1;
        die "out of sequence\n" unless $seq eq "$next";
        Depot::Journal::apply($journal, $command, 1);
        $! = 0;
    }
    die "ledger read failed: $!\n" if $!;
    close($in) or die "close ledger: $!\n";
    return $journal;
}

# Caller owns the directory lock. Readers see either complete generation.
sub publish($path: Str, $history: Str): Str {
    open my $out, '>:raw', "$path.new" or die "stage: $!\n";
    print {$out} $history or die "write: $!\n";
    close($out) or die "flush: $!\n";
    rename("$path.new", $path) or die "commit: $!\n";
    return $path;
}

sub commit($dir: Str, $lines: ArrayRef<Str>, $expect: Int): Str {
    open my $lock, '>>', "$dir/write.lock" or die "open lock: $!\n";
    flock($lock, 2) or die "lock: $!\n";
    my $journal = load($dir);
    my $revision = $journal->{revision};
    die "stale revision\n" if $expect >= 0 && $revision != $expect;
    my $receipts = '';
    for my $command (@$lines) {
        my $reply = Depot::Journal::apply($journal, $command, 0);
        $receipts .= "$reply\n";
    }
    Depot::Audit::verify($journal->{state});
    publish("$dir/ledger", $journal->{history}) if $journal->{revision} != $revision;
    return $receipts;
}

1;
