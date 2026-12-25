package Orders;
use Kataron;
use Pricing;

def Receipt: Type = +{ status: Str, id: Str, sku: Str, qty: Int, total: Int };

sub result($status: Str, $id: Str, $sku: Str, $qty: Int, $total: Int): Receipt {
    return +{ status => $status, id => $id, sku => $sku, qty => $qty, total => $total };
}

# One private directory per shop. The lock must survive replacement of the ledger.
sub request($dir: Str, $id: Str, $sku: Str, $qty: Int, $create: Bool): Receipt {
    die "bad key" unless $id =~ /\A[a-zA-Z0-9_-]{8,64}\z/;
    my $item = +{ sku => 'MUG', price => 1800, stock => 8 };
    my $path = "$dir/orders.tsv";
    open my $lock, '>>', "$dir/orders.lock" or die "open lock";
    flock($lock, 2) or die "lock";  # LOCK_EX
    open my $in, '<', $path or die "open ledger";
    my $history = '';
    my $sold = 0;
    my $found = 0;
    my $amount = 0;
    my %seen;
    local $! = 0;
    while (my $line = <$in>) {
        die "corrupt ledger" unless $line =~ /\A([a-zA-Z0-9_-]{8,64})\tMUG\t([1-8])\t([1-9][0-9]{0,7})\n\z/;
        my $key = $1;
        my $count = int($2);
        my $total = int($3);
        die "duplicate order" if $seen{$key}++;
        $history .= $line;
        $sold += $count;
        if ($key eq $id) {
            $found = $count;
            $amount = $total;
        }
    }
    die "read ledger" if $!;
    close($in) or die "close ledger";
    die "inventory mismatch" if $sold > $item->{stock};
    if ($found) {
        if ($create && ($qty != $found || $sku ne $item->{sku})) {
            return result('conflict', $id, $sku, $qty, 0);
        }
        return result('ok', $id, $item->{sku}, $found, $amount);
    }
    return result('missing', $id, $sku, 0, 0) unless $create && $sku eq $item->{sku};
    return result('stock', $id, $sku, $qty, 0) if $qty > $item->{stock} - $sold;
    my $quote = Pricing::quote($item, $qty);
    my $charge = $quote->{total};
    open my $out, '>', "$path.tmp" or die "stage";
    print {$out} "$history$id\tMUG\t$qty\t$charge\n" or die "write";
    close($out) or die "flush";
    rename("$path.tmp", $path) or die "commit";
    return result('created', $id, $sku, $qty, $charge);
}

1;
