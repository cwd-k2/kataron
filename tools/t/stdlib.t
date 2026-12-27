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
    -X __CLASS__ break class continue do eval field format goto grep
    import last local m// map method my next no our package q/STRING/
    qq/STRING/ qr/STRING/ qw/STRING/ qx/STRING/ redo require return s/// sort
    state sub tr/// undef use y///
);
SKIP: {
    skip 'standard Perl baseline is 5.40', 7 if $] < 5.040;
    is system($^X,'tools/bin/kataron-dev','operators','--check'),0,'Perl definitions match the embedded operators';
    my %index = %Pod::Functions::Type;
    # Later releases have additional block operators.
    delete @index{qw(any all)} if $] >= 5.041;
    is_deeply [sort grep { !$declared{$_} } keys %index], [sort keys %separate],
        'classify every perlfunc entry outside the named contracts';
    is_deeply [sort grep { !exists $index{$_} } keys %declared], [],
        'all declared names are documented by Perl';
    my $json = capture($^X, '-Iperl/lib', '-Iext/stdlib', '-Iext/syntax',
        '-MKataron::Perl::Rules', '-MKataron::Perl::Syntax',
        '-e', 'print Kataron::Rules::rules_json()');
    my $rules = decode_json($json)->{rules};
    my $source = read_file("$root/Rules.pm") . read_file("ext/syntax/Kataron/Perl/Syntax.pm");
    my @expected;
    while ($source =~ /add_(?:fact|rule)\('([^']+)',([^;]+)\);/g) {
        my ($name, $terms) = ($1, $2);
        my ($head, @body) = map { [split] } $terms =~ /\[qw\((.*?)\)\]/g;
        push @expected, +{ name => $name, head => $head, body => \@body };
    }
    is_deeply $rules, [sort { $a->{name} cmp $b->{name} } @expected],
        'native collection preserves each head and its ordered premises';
    # Never execute dump. Only compile its three valid operand forms.
    is system($^X, '-c', '-e', 'use v5.40; sub f ($s) { CORE::dump; CORE::dump LABEL; CORE::dump $s }'), 0,
        'qualified dump accepts an omitted, static or dynamic label';
    my $locks = capture($^X, '-e', q{
        use v5.40;
        my $x=42; my @a=(1,2); my %h=(id=>1); sub f { 42 }
        say join " ", lock($x), ref(lock(@a)), ref(lock(%h)), ref(lock(&f));
    });
    is $locks, "42 ARRAY HASH CODE\n", 'lock observes a value or returns an aggregate reference';
    my $out = capture($^X, '-e', 'use v5.40; local $_="topic"; say; say(); say $_; CORE::say; CORE::say();');
    is $out, "topic\n" x 5, 'Perl uses the topic for omitted output operands';
}
done_testing;
