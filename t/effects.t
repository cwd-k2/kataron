use v5.40;
use Test::More;
use Kataron -runtime;
use Kataron::Rules qw(effect instance rule rules_json);
use JSON::PP qw(decode_json);

BEGIN {
    effect qw(Network Audit);
    rule 'remote', [emits => 'Network'], [call => 'API::get'];
    instance 'Offline(![Audit, IO])';
    instance 'Allowed(!e) where Offline(!e)';
}
my $rows = decode_json(rules_json())->{rules};
ok grep({ $_->{name} eq 'effect Network' } @$rows);
my ($fact) = grep { $_->{name} eq 'instance Offline(![Audit, IO])' } @$rows;
is_deeply $fact->{head}, ['Offline', ['effects', ['Audit','IO']]];
ok grep({ $_->{name} eq 'instance Allowed(!e) where Offline(!e)' } @$rows);
is effect('Late'), 0, 'theory is frozen';
sub run :T((-> a !e) -> a !e where !e <: ![IO]) ($f) { $f->() }
is run(sub { 42 }),42;
sub keep :T({id: Int, ..r} -> {id: Int, ..r}) ($x) { $x }
sub drop_tail :T({id: Int, ..r} -> {id: Int, ..r}) ($x) { +{id=>$x->{id}} }
sub wrong_tail :T({id: Int, ..r} -> {id: Int, ..r}) ($x) { +{%$x, name=>42} }
my %row = (id=>1,name=>'ok');
is keep(\%row)->{name},'ok';
is keep({id=>3,other=>4})->{other},4;
for my $f (\&drop_tail, \&wrong_tail) {
    eval { my $bad=$f->(\%row) };
    like $@, qr/return expected record/;
}
done_testing;
