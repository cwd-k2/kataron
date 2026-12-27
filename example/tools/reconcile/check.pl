package Reconcile;
use v5.40;
use Kataron;

# One currency, integer minor units. A missing invoice has no expected
# amount, even when its payments add up to a perfectly valid integer.
def Account: Type = +{ due: Int | Undef, paid: Int };
def Ledger: Type = HashRef<Account>;

sub identifier($id: Str, $where: Str): Str {
    die "$where: invalid identifier\n" unless $id =~ /\A[A-Za-z0-9][A-Za-z0-9._-]{0,63}\z/;
    return $id;
}

sub amount($text: Str, $where: Str): Int {
    die "$where: expected a positive amount in minor units\n"
        unless $text =~ /\A[0-9]{1,12}\z/ && $text > 0;
    return int($text);
}

sub rows($path: Str, $accept: [State | Exn](Str, Str) -> Undef): Void {
    open my $in, '<:raw', $path or die "open $path: $!\n";
    my $number = 0;
    local $! = 0;
    while (my $row = <$in>) {
        ++$number;
        $row =~ s/\r?\n\z//;
        $accept->($row, "$path:$number");
        $! = 0;
    }
    die "read $path: $!\n" if $!;
    close $in or die "close $path: $!\n";
}

sub load_ledger($invoices: Str, $payments: Str): Ledger {
    my $ledger: Ledger = +{};
    my %seen: Hash<Int>;
    rows($invoices, sub ($row, $where) {
        my @fields = split /\t/, $row, -1;
        die "$where: expected invoice and amount\n" unless @fields == 2;
        my $id = identifier($fields[0], $where);
        die "$where: duplicate invoice $id\n" if exists $ledger->{$id};
        $ledger->{$id} = +{ due => amount($fields[1], $where), paid => 0 };
        return undef;
    });
    rows($payments, sub ($row, $where) {
        my @fields = split /\t/, $row, -1;
        die "$where: expected payment, invoice and amount\n" unless @fields == 3;
        my $payment = identifier($fields[0], $where);
        my $id = identifier($fields[1], $where);
        die "$where: duplicate payment $payment\n" if exists $seen{$payment};
        $seen{$payment} = 1;
        my $paid = amount($fields[2], $where);
        my $account = $ledger->{$id};
        unless (defined $account) {
            my $new: Account = +{ due => undef, paid => 0 };
            $account = $new;
        }
        $account->{paid} += $paid;
        die "$where: total exceeds 12 digits\n" if $account->{paid} > 999999999999;
        $ledger->{$id} = $account;
        return undef;
    });
    return $ledger;
}

sub difference[Pure]($account: Account): Str | Undef {
    my $due = $account->{due};
    my $paid = $account->{paid};
    return "unknown\t-\t$paid\t-" unless defined $due;
    my $delta = $paid - $due;
    return undef if $delta == 0;
    my $kind = $delta < 0 ? 'short' : 'over';
    return "$kind\t$due\t$paid\t$delta";
}

my @paths = @ARGV;
die "usage: check.pl INVOICES.tsv PAYMENTS.tsv\n" unless @paths == 2;
my $ledger = load_ledger($paths[0], $paths[1]);
my $issues = 0;
say "invoice\tissue\tdue\tpaid\tpaid_minus_due";
for my $id (sort keys %$ledger) {
    my $account = $ledger->{$id} // die "lost account $id\n";
    my $summary = difference($account);
    next unless defined $summary;
    say "$id\t$summary";
    ++$issues;
}
exit 1 if $issues;
