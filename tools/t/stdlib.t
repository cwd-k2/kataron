use v5.36;
use Test::More;
use Pod::Functions ();
use JSON::PP qw(decode_json);
use Kataron::Dev::IO qw(read_file capture);

my $root = 'ext/stdlib/Kataron/Perl';
my %declared;
for my $path (sort glob "$root/*.pt") {
    my $source = read_file($path);
    for my $name ($source =~ /^sub (\w+)/mg) {
        die "duplicate declaration $name" if $declared{$name}++;
    }
}
# The Perl 5.40 index includes syntax as well as callable operators.
my %separate = map { $_ => 1 } qw(
    -X __CLASS__ break class continue do dump eval field format goto grep
    import last local lock m// map method my next no our package q/STRING/
    qq/STRING/ qr/STRING/ qw/STRING/ qx/STRING/ redo require return s/// sort
    state sub tr/// undef use y///
);
SKIP: {
    skip 'standard Perl baseline is 5.40', 4 if $] < 5.040;
    my %index = %Pod::Functions::Type;
    # Later releases have additional block operators.
    delete @index{qw(any all)} if $] >= 5.041;
    is_deeply [sort grep { !$declared{$_} } keys %index], [sort keys %separate],
        'classify every perlfunc entry outside the named contracts';
    is_deeply [sort grep { !exists $index{$_} } keys %declared], [],
        'all declared names are documented by Perl';
    my $json = capture($^X, '-Iperl/lib', '-Iext/stdlib', '-MKataron::Perl::Rules',
        '-e', 'print Kataron::Rules::rules_json()');
    my $facts = decode_json($json)->{rules};
    my @expected = map { [split] } read_file("$root/Rules.pm") =~ /\[qw\(([^)]+)\)\]/g;
    is_deeply [sort map { join ' ', $_->{head}->@* } @$facts],
              [sort map { join ' ', @$_ } @expected], 'native collection matches the literal rule heads';
    my $out = capture($^X, '-e', 'use v5.40; local $_="topic"; say; say(); say $_; CORE::say; CORE::say();');
    is $out, "topic\n" x 5, 'Perl uses the topic for omitted output operands';
}
done_testing;
