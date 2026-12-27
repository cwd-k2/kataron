use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';

def Port: Type = Int;
package UserId {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub UserId($v: Int): UserId { bless +{value => $v}, 'UserId' }
sub port($p: Port | Undef = undef): Port { $p // 80 }
sub two(): Int { return (1,2) }
sub wrong(): Int { "x" }
sub identity<t: Type>($x: t): t { $x }
sub record($q: +{ a?: ArrayRef<Int> }): Str { 'ok' }
sub get_id($id: UserId): Int { UserId::unwrap($id) }
sub context(): Str { wantarray ? "list" : "scalar" }

is port(0),0;
is port(),80;
is port(3.0),3,'whole numeric value';
is port('12'),12,'numeric string at runtime boundary';
is port(2.5e1),25,'integral scientific value';
for my $bad (1/2, '0.25', 'Inf', 'NaN') {
    eval {port($bad)};
    like $@,qr/argument .*expected/,"reject noninteger $bad";
}
eval { port("bad") }; like $@, qr/argument .*expected/;
is scalar(two()),2;
eval { my @r=two() }; like $@, qr/one result/;
eval { my $r=wrong() }; like $@, qr/return expected Int/;
is identity('x'),'x';
is identity(123),123;
is record(+{a=>[1,2]}),'ok';
is record(+{}),'ok';
eval {record(+{a=>['a']})}; like $@, qr/expected record/;
is get_id(UserId(3)),3;
eval { get_id(3) };like $@,qr/expected object/;
my $p: Int = 42;
eval {$p = "error"};like $@,qr/assignment/;
is $p,42;
is scalar(context()),"scalar";
is_deeply [context()],["list"];
ok !exists $INC{'PPI.pm'};
done_testing;
