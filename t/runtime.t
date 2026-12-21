use v5.40;
use Test::More;
use Typist -runtime;

BEGIN {
    typedef Port => 'Int';
    newtype UserId => 'Int';
}
sub port :Sig(Port? -> Port) ($p=undef) { $p // 80 }
sub two :Sig(-> Int) () { return (1,2) }
sub wrong :Sig(-> Int) () { "x" }
sub identity :Sig(<T> T -> T) ($x) { $x }
sub record :Sig({a? => ArrayRef[Int]} -> Str) ($q) { 'ok' }
sub get_id :Sig(UserId -> Int) ($id) { UserId::coerce($id) }
sub context :Sig(-> Str) () { wantarray ? "list" : "scalar" }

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
my $p :Sig(Int) = 42;
eval {$p = "error"};like $@,qr/assignment/;
is $p,42;
is scalar(context()),"scalar";
is_deeply [context()],["list"];
ok !exists $INC{'PPI.pm'};
done_testing;
