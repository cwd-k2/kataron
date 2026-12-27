package Kataron::Dev::Companion;
use v5.36;
use Config;
use File::Temp;
use Kataron::Dev::IO qw(capture checked read_file write_file same);
use Kataron::Dev::LSP;

# Navigator may publish compile diagnostics before the Critic subprocess
# finishes, then publish the previous Critic result during the next edit.
sub wait_for_critic ($server, $file, $broken) {
    while (1) {
        my $msg = $server->receive;
        next unless ($msg->{method} // '') eq 'textDocument/publishDiagnostics';
        my $params = $msg->{params};
        next unless $params->{uri} eq Kataron::Dev::LSP::uri($file);
        my @issues = $params->{diagnostics}->@*;
        return if !$broken && !@issues;
        return if $broken && grep {
            $_->{source} eq 'perlnavigator' && $_->{message} =~ /RequireUseStrict/
        } @issues;
    }
}

sub run ($options) {
    my $navigator = $options->{navigator} // die "Provide --navigator PATH to perlnavigator\n";
    my $root = File::Temp->newdir;
    mkdir "$root/lib" or die $!;
    my $file = "$root/show.pl";
    for my $path ('show.pl', 'lib/Ticket.pm') {
        my $tidy = capture(qw(perltidy -npro -st), "example/first/$path");
        write_file("$root/$path", $tidy);
        checked(qw(perlcritic --noprofile --severity 5), "$root/$path");
    }
    write_file("$root/lib/Ticket.pt", read_file('example/first/lib/Ticket.pt'));
    checked($options->{binary}, qw(check --strict --root), "$root");
    my $good = read_file($file);
    my $bad = $good =~ s/use strict;//r;
    $bad =~ s/\b42\b/'oops'/ or die "Missing ticket number\n";

    my $features;
    Kataron::Dev::LSP::with_server([$options->{binary}, 'lsp'], "$root",
        +{initializationOptions => +{mode => 'companion'}}, sub ($server, $caps) {
            $features = $caps;
            $server->edit($file, 1, $bad);
            $server->published($file, 1, [['TypeMismatch', 3]]);
            $server->edit($file, 2, $good);
            $server->published($file, 2, []);
        });
    local $ENV{PERL5LIB} = join $Config{path_sep}, "$root/lib", grep { defined && length } $ENV{PERL5LIB};
    Kataron::Dev::LSP::with_server([$navigator, '--stdio'], "$root", +{}, sub ($server, $caps) {
        my @overlap = sort grep { /Provider$/ && $caps->{$_} } keys %$features;
        same(\@overlap, [], 'overlapping LSP providers');
        $server->edit($file, 1, $bad);
        wait_for_critic($server, $file, 1);
        $server->edit($file, 2, $good);
        wait_for_critic($server, $file, 0);
    });
    say "Companion check passed for TypeMismatch, RequireUseStrict and repair";
}
1;
