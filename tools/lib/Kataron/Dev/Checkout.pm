package Kataron::Dev::Checkout;
use v5.36;
use IO::Socket::INET;
use IPC::Open2;
use JSON::PP qw(decode_json);
use File::Temp;
use POSIX ();
use Kataron::Dev::IO qw(same read_file write_file capture);

sub serve ($socket) {
    my $line = <$socket> // die "No HTTP request\n";
    my ($method, $query) = $line =~ m{^(GET|POST) /orders(?:\?([^\s]*))? HTTP/1\.1\r\n$}
        or die "Invalid HTTP request\n";
    my %headers;
    while (my $header = <$socket>) {
        last if $header eq "\r\n";
        my ($key, $value) = $header =~ /^([^:]+): (.*)\r\n$/ or die "Bad header\n";
        $headers{lc $key} = $value;
    }
    my $size = $headers{'content-length'} // 0;
    die "Invalid body size\n" unless $size =~ /^\d+$/ && $size <= 512;
    my $body = '';
    while (length($body) < $size) {
        read($socket, $body, $size-length($body), length($body)) or die "Short request\n";
    }
    local @ENV{qw(REQUEST_METHOD QUERY_STRING CONTENT_TYPE CONTENT_LENGTH)} =
        ($method, $query // '', $headers{'content-type'} // '', $size);
    my $errors = File::Temp->new;
    my $pid;
    my ($reader, $writer);
    {
        local *STDERR;
        open STDERR, '>&', $errors or die $!;
        $pid = open2($reader, $writer, $^X, '-Mblib=perl', '-Iexample/checkout/lib', 'example/checkout/orders.pl');
    }
    print {$writer} $body or die $!;
    close $writer;
    local $/;
    my $response = <$reader>;
    waitpid($pid, 0) == $pid && $? == 0 or die "CGI failed\n";
    die read_file("$errors") if -s $errors;
    $response =~ s{^Status: }{HTTP/1.1 } or die "Missing CGI status\n";
    print {$socket} $response or die $!;
}
sub response ($socket) {
    local $/;
    my ($headers, $body) = split /\r\n\r\n/, scalar(<$socket>), 2;
    die "Invalid HTTP response\n" unless defined $body && $headers =~ /\r\nContent-Type: application\/json(?:\r\n|\z)/i;
    my ($code) = $headers =~ m{^HTTP/1\.1 (\d+)} or die "Missing status\n";
    return [0+$code, decode_json($body)];
}
# Queue the clients first, launch an independent CGI worker for each socket,
# then collect responses. No request waits for another before touching storage.
sub batch ($listener, $statuses, @requests) {
    my (@clients, @workers);
    for my $data (@requests) {
        my $client = IO::Socket::INET->new(PeerAddr => $listener->sockhost, PeerPort => $listener->sockport,
            Proto => 'tcp', Timeout => 10) or die $!;
        my $request = $data =~ /&/ ? "POST /orders" : "GET /orders?$data";
        my $body = $data =~ /&/ ? $data : '';
        print {$client} "$request HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/x-www-form-urlencoded\r\n",
            "Content-Length: ".length($body)."\r\n\r\n$body" or die $!;
        push @clients, $client;
    }
    for (@clients) {
        my $socket = $listener->accept or die $!;
        my $pid = fork // die $!;
        if (!$pid) {
            alarm 12;
            eval { serve($socket); 1 } or do { warn $@; POSIX::_exit(1) };
            close $socket;
            POSIX::_exit(0);
        }
        push @workers, $pid;
        close $socket;
    }
    my $failed = 0;
    for my $pid (@workers) { $failed++ if waitpid($pid, 0) != $pid || $? }
    die "Failed HTTP workers\n" if $failed;
    my @results = map { response($_) } @clients;
    same([sort { $a <=> $b } map { $_->[0] } @results], $statuses, 'HTTP status');
    return map { $_->[1] } grep { $_->[0] < 300 } @results;
}
sub run ($args) {
    my $lib = File::Temp->newdir;
    write_file("$lib/Warehouse.pm", q{package Warehouse; sub lookup { +{amount=>1800, available=>8} } 1;});
    same(capture($^X, "-Mblib=perl", "-I$lib", "-Iexample/checkout/lib", "tests/fixtures/checkout/order.pl"),
        "4200\n", "ordinary Perl client with typed pricing");
    my $dir = File::Temp->newdir;
    local $ENV{CHECKOUT_DIR} = "$dir";
    my $ledger = "$dir/orders.tsv";
    write_file($ledger, '');
    my $server = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 8,
        Proto => 'tcp', Timeout => 15) or die $!;
    my $body = 'id=order001&sku=MUG&qty=2';
    batch($server, [400], "$body&price=1");
    batch($server, [404], 'id=order001');
    my @retries = batch($server, [200,200,200,201], ($body) x 4);
    same([map { $_->{total} } @retries], [(4200) x 4], 'retry total');
    my ($first) = batch($server, [200], 'id=order001');
    same($first->{total}, 4200, 'first order');
    batch($server, [409], $body =~ s/2$/3/r);
    my ($winner) = batch($server, [201,409,409,409], map { "id=order00$_&sku=MUG&qty=6" } 2..5);
    my ($last) = batch($server, [200], "id=$winner->{id}");
    same($last->{total}, 10800, 'last order');
    same(scalar(split /\n/, read_file($ledger)), 2, 'orders');
    batch($server, [409], 'id=order009&sku=MUG&qty=1');
    say 'HTTP checkout passed. Two orders, eight units, 15000 JPY including shipping.';
}
1;
