package Kataron::Dev::LSP;
use v5.36;
use IPC::Open2;
use JSON::PP qw(decode_json);
use Kataron::Dev::IO qw(json same);

sub uri ($path) {
    $path =~ s{([^A-Za-z0-9_./~-])}{sprintf '%%%02X', ord $1}ge;
    return "file://$path";
}
sub send ($self, $method, $params, $id = undef) {
    my $message = +{ jsonrpc => '2.0', method => $method, params => $params };
    $message->{id} = $id if defined $id;
    my $bytes = json($message);
    print {$self->{writer}} "Content-Length: ".length($bytes)."\r\n\r\n$bytes" or die $!;
}
sub receive ($self) {
    my $fh = $self->{reader};
    my $length;
    while (1) {
        my $header = <$fh> // die "Unexpected LSP EOF\n";
        last if $header eq "\r\n";
        $header =~ /^([^:]+):\s*(.*?)\r\n\z/ or die "Invalid LSP header\n";
        next unless lc($1) eq 'content-length';
        my $size = $2;
        die "Invalid LSP length\n" if defined $length || $size !~ /^[1-9][0-9]*$/;
        $length = $size;
    }
    die "Missing LSP length\n" unless defined $length;
    my $data = '';
    while (length($data) < $length) {
        read($fh, $data, $length - length($data), length($data)) or die "Truncated LSP reply\n";
    }
    return decode_json($data);
}
sub request ($self, $method, $params = undef, $notify = undef) {
    my $id = ++$self->{seq};
    $self->send($method, $params, $id);
    while (1) {
        my $reply = $self->receive;
        unless (defined $reply->{id}) {
            $notify->($reply) if $notify;
            next;
        }
        die "LSP response mismatch: ".json($reply) if $reply->{id} != $id || exists $reply->{error};
        return $reply->{result};
    }
}
sub edit ($self, $file, $version, $text) {
    my $doc = +{uri => uri($file), version => $version};
    return $self->send('textDocument/didOpen', +{textDocument => +{%$doc, languageId => 'perl', text => $text}})
        if $version == 1;
    $self->send('textDocument/didChange', +{textDocument => $doc, contentChanges => [+{text => $text}]});
}
sub published ($self, $file, $version, $expected, $columns = 0) {
    while (1) {
        my $reply = $self->receive;
        next unless ($reply->{method} // '') eq 'textDocument/publishDiagnostics';
        my $p = $reply->{params};
        next unless $p->{uri} eq uri($file);
        same($p->{version}, $version, 'diagnostic version');
        my @issues = map {
            my $at = $_->{range}{start};
            [$_->{code}, $at->{line}, $columns ? $at->{character} : ()]
        } $p->{diagnostics}->@*;
        same(\@issues, $expected, "LSP $file");
        return;
    }
}
sub session ($binary, $root, $action) {
    with_server([$binary, 'lsp'], $root, +{}, $action);
}
sub with_server ($command, $root, $init_options, $action) {
    my $pid = open2(my $reader, my $writer, @$command);
    binmode $writer;
    binmode $reader;
    $writer->autoflush(1);
    my $self = bless +{reader => $reader, writer => $writer}, __PACKAGE__;
    local $SIG{ALRM} = sub { die "LSP timeout\n" };
    local $SIG{PIPE} = 'IGNORE';
    alarm 120;
    my $ok = eval {
        my $init = $self->request('initialize', +{rootUri => uri($root), capabilities => +{}, %$init_options});
        $self->send('initialized', +{});
        $action->($self, $init->{capabilities});
        $self->request('shutdown');
        $self->send('exit', undef);
        close $writer;
        waitpid($pid, 0) == $pid && $? == 0 or die "LSP failed\n";
        1;
    };
    my $error = $@;
    alarm 0;
    unless ($ok) {
        kill 'KILL', $pid;
        waitpid $pid, 0;
        die $error;
    }
}
1;
