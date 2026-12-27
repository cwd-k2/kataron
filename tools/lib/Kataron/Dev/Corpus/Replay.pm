package Kataron::Dev::Corpus::Replay;
use v5.36;
use Exporter 'import';
use Kataron::Dev::IO qw(same);
use Kataron::Dev::LSP;
our @EXPORT_OK = qw(replay);

# A module edit can republish diagnostics for other open documents.
# Use the next query as a barrier and compare the complete visible state.
sub publish ($server, $open, $file, $text, $report) {
    my $uri = Kataron::Dev::LSP::uri($file);
    my $version = ++$open->{$uri}{version};
    delete $open->{$uri}{issues};
    $server->edit($file, $version, $text);
    $server->request('textDocument/documentSymbol', +{textDocument => +{uri => $uri}}, sub ($message) {
        return unless ($message->{method} // '') eq 'textDocument/publishDiagnostics';
        my $p = $message->{params};
        my $doc = $open->{$p->{uri}} // return;
        same($p->{version}, $doc->{version}, $p->{uri});
        $doc->{issues} = [map {
            my ($start, $end) = $_->{range}->@{qw(start end)};
            [$_->@{qw(code message severity)}, $start->@{qw(line character)}, $end->@{qw(line character)}]
        } $p->{diagnostics}->@*];
    });
    my %expected;
    for my $d ($report->{diagnostics}->@*) {
        push $expected{Kataron::Dev::LSP::uri($d->{file})}->@*, [
            $d->@{qw(code message)}, $d->{severity} eq 'hint' ? 4 : 1,
            map { $_-1 } $d->@{qw(line column endLine endColumn)}
        ];
    }
    for my $key (keys %$open) {
        same($open->{$key}{issues}, $expected{$key} // [], "LSP $key");
    }
}

sub replay ($binary, $root, $edits) {
    Kataron::Dev::LSP::session($binary, $root, sub ($server, $caps) {
        my %open;
        publish($server, \%open, @$_) for @$edits;
    });
}
1;
