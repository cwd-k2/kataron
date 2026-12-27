package Kataron::Dev::Operators;
use v5.36;
use Kataron::Dev::IO qw(capture read_file write_file);
use JSON::PP qw(decode_json);
sub run ($args) {
    my $path = 'ext/models/type-operators.json';
    my $data = capture($^X, '-Iperl/lib', '-Iext/stdlib', '-MKataron::Operations',
        '-e', 'print Kataron::Rules::rules_json()');
    my $manifest = decode_json($data);
    die "expected pure type operators\n" if !@{$manifest->{rules}}
        || @{$manifest->{goals}} || grep { $_->{head}[0] ne 'operator' } @{$manifest->{rules}};
    if ($args->{check}) {
        die "run perl tools/bin/kataron-dev operators\n" if read_file($path) ne $data;
    } else {
        write_file($path, $data);
    }
}
1;
