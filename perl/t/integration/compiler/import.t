use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

open my $mod, '>', "$dir/Types.pm" or die $!;
print {$mod} <<'PL';
package Types;
use Kataron;
use Exporter 'import';
our @EXPORT_OK = qw(Id identity);
def Id: Type = Int;
sub identity($v: Id): Id { $v }
1;
PL
close $mod;
my $client = "use Kataron;\nuse Types qw(Id identity);\nmy \$i: Id = identity(42);\nsay \$i;\n";
runs($client, "42\n", 'Perl loads the provider normally');
like run("use Kataron ':unknown';\n")->[2], qr/unknown flag/, 'unknown flags fail';
runs("use Kataron; sub check { validate<Int>(1) } say 'ok';\n", "ok\n", 'unused typed operations need no metadata');
for my $op ('validate<Int>(1)', 'resolve<Show<Int>>()') {
    like run("use Kataron; $op;\n")->[2], qr/requires resolved types/, 'type-directed operations fail explicitly';
}
SKIP: {
    skip 'optional compiler tests require cargo build', 4 unless -x $checker;
    runs($client =~ s/use Kataron;/use Kataron ':check';/r, "42\n", 'checked provider');
    my $bad = run("use Kataron ':check';\nmy \$n: Int='oops';\nsay 'never';\n", '-c');
    ok $bad->[0] && !$bad->[1], 'static failure during perl -c';
    like $bad->[2], qr/\Q$file\E:2 .*TypeMismatch/, 'checker reports the real file and line';
    runs("use Kataron ':check';\nsay __LINE__;\nprint <DATA>;\n__DATA__\nend\n","2\nend\n",'check preserves source identity and DATA');
}
done_testing;
