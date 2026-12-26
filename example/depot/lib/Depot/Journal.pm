package Depot::Journal;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Command;
use Depot::Index;
use Depot::Input::Command;

use Exporter 'import';
our @EXPORT_OK = qw(Journal);

def Journal: Type = +{
    state: State, revision: Int, history: Str,
    commands: HashRef<Str>, receipts: HashRef<Str>
};

sub empty(): Journal {
    return +{
        state => Depot::Model::empty(), revision => 0,
        history => "DEPOT/1\n", commands => +{}, receipts => +{}
    };
}

# Store the original reply as well as the command. A retry after later
# orders have changed the stock must return the same receipt.
sub apply($journal: Journal, $line: Str, $replay: Int): Str {
    my $fields = Depot::Input::Command::fields($line);
    my $id = Depot::Input::Command::id($fields);
    if (exists $journal->{commands}{$id}) {
        die "duplicate journal entry\n" if $replay;
        my $previous = Depot::Index::fetch($journal->{commands}, $id);
        die "request conflict: $id\n" if $previous ne $line;
        return Depot::Index::fetch($journal->{receipts}, $id);
    }
    die "journal limit reached\n" if $journal->{revision} >= 10000;
    my $message = Depot::Command::execute($journal->{state}, $fields);
    my $seq = $journal->{revision} + 1;
    my $receipt = "$seq $id $message";
    $journal->{revision} = $seq;
    $journal->{commands}{$id} = $line;
    $journal->{receipts}{$id} = $receipt;
    $journal->{history} .= "$seq $line\n";
    return $receipt;
}

1;
