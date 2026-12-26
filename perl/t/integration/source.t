use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

plan skip_all => 'requires compiler' unless -x $checker;
for my $flags (':check', ':runtime', ':check :runtime') {
    my $head = "use Kataron qw($flags);\n";
    for my $text ("my \$s = <<'TXT';\n__DATA__\nTXT\n", "my \$s = q{\n__END__\n};\n",
                  "=pod\n\n__END__\n\n=cut\n") {
        runs($head.$text.<<'SRC'."raw\xff\n", "42\nraw\xff\n", "$flags preserves embedded text and DATA bytes");
my $answer: Int = 42;
say $answer;
print <DATA>;
__DATA__
SRC
    }
    my $pipe = $head.<<'SRC';
my $text = <<'TXT';
__END__
__DATA__
TXT
print $text;
print <DATA>;
__END__
tail
SRC
    local $ENV{KATARON_BIN} = $checker;
    is_deeply KataronTest::Process::run($pipe, $^X, '-Mblib', '-'),
        [0, "__END__\n__DATA__\ntail\n", ''], "$flags preserves repeated markers from stdin";
    my $bad = run($head."my \$s = <<'TXT';\n__END__\nTXT\nmy \$x: Int = 'bad';\nsay 'unreachable';\n");
    ok $bad->[0] && !$bad->[1] && $bad->[2] =~ /TypeMismatch|expected Int/, "$flags checks after heredoc" or diag explain $bad;
}
done_testing;
