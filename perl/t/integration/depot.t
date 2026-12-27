use v5.40;
use Test::More;
use File::Temp qw(tempdir);
use lib 't/lib';
use KataronTest::Process;

my $app = '../example/depot';
my $dir = tempdir(CLEANUP => 1);
local $ENV{KATARON_BIN} = "$dir/missing";
local $ENV{PATH} = '';

sub start ($input, $entry, @args) {
    return KataronTest::Process::start(
        $input, $^X, '-Mblib', "-I$app/lib", "$app/bin/$entry.pl", $dir, @args
    );
}

sub run ($input, @args) { KataronTest::Process::finish(start($input, @args)) }

sub good ($input, @args) {
    my ($status, $out, $err) = @{run($input, @args)};
    is_deeply [$status, $err], [0, ''], "@args succeeds" or diag $err;
    return $out;
}

sub report (@args) { good('', 'report', @args) }
sub ledger {
    open my $in, '<:raw', "$dir/ledger" or die $!;
    local $/;
    return <$in>;
}

sub refused ($reason, $input, @args) {
    my $before = ledger();
    my ($status, $out, $err) = @{run($input, @args)};
    ok $status && $err =~ $reason, "reject $reason" or diag $err;
    is $out, '', 'no premature receipt';
    is ledger(), $before, 'no partial update';
}

is good('', 'init'), "initialized\n", 'initialize once';
refused(qr/already initialized/, '', 'init');

# A forecast must never post a purchase or advance the ledger revision.
{
    my $saved = $dir;
    $dir = tempdir(CLEANUP => 1);
    good('', 'init');
    good(<<'BATCH', 'post');
b1 ITEM apple 300 200 100 3
b2 ITEM bowl 900 800 200 1
b3 ITEM card 50 20 10 5
b4 ITEM desk 900 700 300 1
b5 SUSPEND desk 1
b6 VENDOR farm 3
b7 BUY incoming farm apple 1 200
BATCH
    my $before = ledger();
    is report('budget', '450'), <<'PLAN', 'inbound units count and later SKUs can spend a remainder';
sku	buy	spend	pending
apple	2	400	0
bowl	0	0	1
card	2	40	3
spent=440 remaining=10 pending=4
PLAN
    like report('budget', '0'), qr/^spent=0 remaining=0 pending=8$/m, 'zero funds';
    like report('budget', '1300'), qr/^spent=1300 remaining=0 pending=0$/m, 'exact funding';
    for my $bad ('-1', '00', '1.5', '1000000000000') {
        my ($status, $out, $err) = @{run('', 'report', 'budget', $bad)};
        ok $status && !length($out) && $err =~ /invalid integer/, "reject budget $bad";
    }
    is ledger(), $before, 'budget planning is read-only';
    $dir = $saved;
}

# The export and import use the same reviewed revision. The existing
# reconciliation program must accept this export without preprocessing.
{
    my $saved = $dir;
    $dir = tempdir(CLEANUP => 1);
    good('', 'init');
    open my $demo, '<', "$app/demo/order.txt" or die $!;
    my $commands = '';
    while (my $command = <$demo>) {
        last if $command =~ / PAY /;
        $commands .= $command;
    }
    close $demo or die $!;
    good($commands, 'post');
    my $before = ledger();
    my $export = report('receivables', 8);
    is $export, "o1\t5280\n", 'headerless input for reconciliation';
    open my $file, '>', "$dir/due.tsv" or die $!;
    print {$file} $export or die $!;
    close $file or die $!;
    my $transfers = "$app/demo/payments.tsv";
    my $review = KataronTest::Process::run('', $^X, '-Mblib',
        '../example/tools/reconcile/check.pl', "$dir/due.tsv", $transfers);
    is_deeply $review, [0, "invoice\tissue\tdue\tpaid\tpaid_minus_due\n", ''], 'two transfers match';
    is ledger(), $before, 'review leaves the journal intact';

    open my $payments, '<', $transfers or die $!;
    my $input = do { local $/; <$payments> };
    close $payments or die $!;
    my $first = "wire1\to1\t3000\n";
    refused(qr/stale revision/, '', 'report', 'receivables', 7);
    refused(qr/require the reviewed revision/, $input, 'post', 'payments');
    refused(qr/stale revision/, $input, 'post', 'payments', 7);
    refused(qr/duplicate journal entry/, $first . $first, 'post', 'payments', 8);
    refused(qr/payment exceeds/, $first . "wire2\to1\t2281\n", 'post', 'payments', 8);
    refused(qr/missing: absent/, $first . "wire2\tabsent\t1\n", 'post', 'payments', 8);
    refused(qr/invalid identifier/, ('x' x 36) . "\to1\t1\n", 'post', 'payments', 8);
    refused(qr/expected transfer/, "wire1\to1\t2\t\n", 'post', 'payments', 8);
    refused(qr/number outside/, "wire1\to1\t0\n", 'post', 'payments', 8);
    my $posted = good($input, 'post', 'payments', 8);
    is $posted, "9 bank-wire1 o1 paid=3000\n10 bank-wire2 o1 paid=2280\n", 'stable bank receipts';
    is report('receivables', 10), '', 'paid orders disappear from export';
    refused(qr/stale revision/, $input, 'post', 'payments', 8);
    refused(qr/duplicate journal entry/, $input, 'post', 'payments', 10);
    is report('receipt', 'bank-wire2'), "10 bank-wire2 o1 paid=2280\n", 'recover receipt after restart';
    like report('audit'), qr/^ok /, 'settlement replays under ordinary PAY semantics';
    $dir = $saved;
}

my $initial = <<'DATA';
a ITEM tea 1000 500 250 10
b ITEM cup 400 200 300 5
c VENDOR pottery 7
d BUY po pottery cup 12 180
e COUNT tea 20
f CUSTOMER shop domestic 10 50000
DATA
like good($initial, 'post', 'commands', 0), qr/^6 f shop$/m, 'sequential receipts';
refused(qr/stale revision/, "g RECEIVE po 8\n", 'post', 'commands', 5);
refused(qr/wrong supplier/, "other\t1\tpo\t8\n", 'post', 'receipts');
my $delivery = "pottery\t22\tpo\t8\r\n";
my $receipt = good($delivery, 'post', 'receipts');
like $receipt, qr/received=8/, 'external receiving slip';
refused(qr/request conflict/, "pottery\t22\tpo\t7\n", 'post', 'receipts');
refused(qr/invalid receiving row/, "pottery\t22\tpo\n", 'post', 'receipts');
refused(qr/over delivery/, "fail RECEIVE po 5\n", 'post');
refused(qr/payment exceeds/, "fail REMIT po 1441\n", 'post');
refused(qr/invalid integer/, "fail COUNT tea -1\n", 'post');
refused(qr/wrong field count/, "fail COUNT tea\n", 'post');
refused(qr/incomplete row/, "fail COUNT tea 2", 'post');
refused(qr/insufficient free stock/, "x ORDER one shop\ny ADD one tea 21\n", 'post');
is report('revision'), "7\n", 'failed batches consume no sequence numbers';

my $sale = <<'DATA';
g SHORT po
h REMIT po 1000
i ORDER one shop
j ADD one tea 4
k ADD one cup 3
l RESIZE one tea 3
m PRICE tea 1400 600
n CONFIRM one
DATA
like good($sale, 'post'), qr/billed=4460 shipping=680/, 'line snapshots survive repricing';
is report('receipt', 'n'), "15 n one billed=4460 shipping=680\n", 'lookup by idempotency key';
is good($delivery, 'post', 'receipts'), $receipt, 'replay on a closed purchase';
is report('revision'), "15\n", 'identical replay is read-only';
like report('stock'), qr/^cup\t8\t3\t5\t0\t0\t1600$/m, 'held, free and inbound are distinct';
refused(qr/below reservations/, "x COUNT cup 1\n", 'post');
refused(qr/expected release/, "x DAMAGE cup 1\ny INSPECT cup 1 sell\n", 'post');
refused(qr/hold/, "x BLOCK shop 1\ny PACK one\n", 'post');
refused(qr/must be packed/, "x SHIP one JP track\n", 'post');
is report('receivables', 15), "one\t4460\n", 'net billed amount';
good("p PAY one 4460\nq PACK one\nr UNPACK one\ns PACK one\nt SHIP one JP track\n", 'post');
refused(qr/not out/, "01,JP,track,OK\n", 'post', 'scanner');
refused(qr/carrier mismatch/, "01,XX,track,OD\n", 'post', 'scanner');
refused(qr/invalid carrier row/, "01,JP,track,OD\n02,JP,track\n", 'post', 'scanner');
good("01,JP,track,OD\n02,JP,track,NA\n", 'post', 'scanner');
like report('exceptions'), qr/^track\tJP\tone\tretry$/m, 'failed delivery queue';
good("03,JP,track,OD\n04,JP,track,OK\n", 'post', 'scanner');
refused(qr/return exceeds/, "x RETURN first one tea 4 sealed\n", 'post');
good("u RETURN first one tea 2 sealed\nv RETURN second one cup 1 damaged\n", 'post');
like report('balances'), qr/refund\t-2160/, 'credit based on original unit prices';
is report('receivables', int(report('revision'))), '', 'a refund is never an incoming payment';
refused(qr/refund exceeds/, "x REFUND one 2161\n", 'post');
good("w REFUND one 2160\n", 'post');
like report('invoice', 'one'), qr/paid=4460 refunded=2160 balance=0/, 'settled invoice';
is report('finance'), "sales=2300 goods_margin=720 receivable=0 payable=440 cash=1300\n",
    'cash, goods margin and outstanding invoices reconcile';
like report('inspection'), qr/^cup\t1\t200$/m, 'damaged stock excluded';
good("x INSPECT cup 1 release\ny MIN cup 10\nz DAMAGE tea 2\naa INSPECT tea 2 scrap\n", 'post');
like report('restock'), qr/^cup\t4\t800$/m, 'procurement recommendation';

good(<<'DATA', 'post');
ab TERMS shop 50000 0
ac ORDER two shop
ad ZONE two island
ae ADD two cup 1
af CONFIRM two
ag PACK two
ah SHIP two JP reject
DATA
good("05,JP,reject,OD\n06,JP,reject,NA\n07,JP,reject,RT\n", 'post', 'scanner');
like report('orders'), qr/^two\tshop\trefused\t1840\t1840\t0$/m, 'refusal reverses freight';
refused(qr/on hold/, "ai HOLD pottery 1\naj BUY p2 pottery cup 2 300\n", 'post');
refused(qr/suspended/, "ai SUSPEND cup 1\naj ORDER three shop\nak ADD three cup 1\n", 'post');

# Two independent writers compete for all remaining cups. Exactly one wins.
my @writers = map { start("ord$_ ORDER $_ shop\nadd$_ ADD $_ cup 6\n", 'post') } qw(red blue);
my @results = map { KataronTest::Process::finish($_) } @writers;
is scalar(grep { $_->[0] == 0 } @results), 1, 'one winner';
is scalar(grep { $_->[2] =~ /insufficient free stock/ } @results), 1, 'one stock rejection';
my $winner = $results[0][0] ? 'blue' : 'red';
good("cancel CANCEL $winner\n", 'post');
like report('stock'), qr/^cup\t6\t0\t6\t/m, 'cancel releases reservation';
is report('audit'), "ok items=2 orders=3 customers=1 vendors=1\n", 'cross-ledger audit';
for my $name (qw(queue purchases vendors customers manifest credits)) {
    like report($name), qr/\t/, "$name report";
}

open my $file, '>>:raw', "$dir/ledger" or die $!;
print {$file} "999 bad COUNT tea 5\n";
close $file or die $!;
refused(qr/out of sequence/, "late COUNT tea 1\n", 'post');
done_testing;
