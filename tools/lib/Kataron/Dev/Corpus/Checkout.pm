package Kataron::Dev::Corpus::Checkout;
use v5.36;
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file same);
use Kataron::Dev::LSP;
use Kataron::Dev::Corpus::Runner qw(check);

# All fixtures use ASCII. Positions here and in LSP are zero-based.
sub query ($server, $file, $method, $line, $column) {
    return $server->request("textDocument/$method", +{
        textDocument => +{uri => Kataron::Dev::LSP::uri($file)},
        position => +{line => $line, character => $column},
    });
}

sub compare ($binary, $server, $app, $version, $pm, $pt, $expected, $price, $match) {
    my $present = -e $pt;
    my $report = check($binary, [$app, $pm], $present ? [$pt] : []);
    my @issues = map { [$_->{code}, $_->{line}-1, $_->{column}-1] } $report->{diagnostics}->@*;
    same(\@issues, $expected, "CLI version $version");
    $server->published($app, $version, \@issues, 1);
    my %types = map { $_->{name} => $_->{type} } grep { $_->{file} eq $app } $report->{types}->@*;
    for my $probe (['$price', 6, $price], ['$match', 7, $match], ['$total', 10, 'Int']) {
        my ($name, $line, $expected_type) = @$probe;
        same($types{$name}, $expected_type, "CLI $name");
        my $hover = query($server, $app, 'hover', $line, 5);
        my $value = $hover->{contents}{value} // '';
        die "Hover $name: $value\n" unless $value =~ /\Q$name: $expected_type\E(?:\n|\z)/;
    }
    my $def = query($server, $app, 'definition', 5, 25);
    if ($present) {
        same($def->{uri}, Kataron::Dev::LSP::uri($pt), 'provider');
        same($def->{range}{start}, +{line=>1, character=>4}, 'lookup definition');
    } else {
        same($def, undef, 'removed provider');
    }
}

sub run ($options) {
    my $root = File::Temp->newdir;
    mkdir "$root/lib" or die $!;
    my ($app, $pm, $pt) = map { "$root/$_" } qw(order.pl lib/Pricing.pm lib/Warehouse.pt);
    my $client = read_file('tests/fixtures/checkout/order.pl');
    my $contract = read_file('tests/fixtures/checkout/lib/Warehouse.pt');
    write_file($pm, read_file('example/checkout/lib/Pricing.pm'));
    write_file($pt, $contract);
    write_file($app, $client);
    Kataron::Dev::LSP::session($options->{binary}, "$root", sub ($server, $caps) {
        my $version = 0;
        my $verify = sub (@args) { compare($options->{binary}, $server, $app, $version, $pm, $pt, @args) };
        my $edit = sub ($text, @args) {
            write_file($app, $text);
            $server->edit($app, ++$version, $text);
            $verify->(@args);
        };
        my $change = sub ($event, $text, @args) {
            if (defined $text) { write_file($pt, $text) }
            else { unlink $pt or die $! }
            $server->send('workspace/didChangeWatchedFiles', +{changes => [
                +{uri => Kataron::Dev::LSP::uri($pt), type => $event},
            ]});
            $verify->(@args);
        };
        my @good = ([], 'Int', 'Int | Undef');
        my $bad = [['TypeMismatch', 9, 27]];
        $edit->($client, @good);
        $edit->($client =~ s/amount/missing/r, [['UnknownField', 6, 12], ['Unchecked', 9, 27]], 'Unchecked', 'Unchecked');
        $edit->($client, @good);
        $edit->($client =~ s/\$_ > 0/\$_ = "oops"; 1/r, $bad, 'Int', 'Int | Str | Undef');
        $edit->($client, @good);
        $change->(2, $contract =~ s/amount: Int/amount: Str/r, [['TypeMismatch', 7, 20], @$bad], 'Str', 'Str | Undef');
        $change->(2, $contract, @good);
        $change->(3, undef, [['Unchecked', 5, 12], ['Unchecked', 9, 27]], 'Unchecked', 'Unchecked');
        $change->(1, $contract, @good);
    });
    say 'Checkout client passed CLI and live LSP edits';
}
1;
