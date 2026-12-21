use v5.40;
use Test::More;
use Typist -runtime;

BEGIN {
    type Port => 'Int';
    newtype UserId => 'Int';
}
sub port :T(Port? -> Port) ($p=undef) { $p // 80 }
sub two :T(-> Int) () { return (1,2) }
sub wrong :T(-> Int) () { "x" }
sub identity :T(<T> T -> T) ($x) { $x }
sub record :T({a?: [Int]} -> Str) ($q) { 'ok' }
sub get_id :T(UserId -> Int) ($id) { UserId::unwrap($id) }
sub context :T(-> Str) () { wantarray ? "list" : "scalar" }

is port(0),0;
is port(),80;
eval { port("bad") }; like $@, qr/argument 1 expected/;
is scalar(two()),2;
eval { my @r=two() }; like $@, qr/one result/;
eval { my $r=wrong() }; like $@, qr/return expected Int/;
is identity('x'),'x';
is identity(123),123;
is record({a=>[1,2]}),'ok';
is record({}),'ok';
eval {record({a=>['a']})}; like $@, qr/expected record/;
is get_id(UserId(3)),3;
eval { get_id(3) };like $@,qr/expected named/;
my $p :T(Int) = 42;
eval {$p = "error"};like $@,qr/assignment/;
is $p,42;
is scalar(context()),"scalar";
is_deeply [context()],["list"];
ok !exists $INC{'PPI.pm'};
done_testing;
