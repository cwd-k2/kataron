use v5.36;
use Test::More;
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file);
use Kataron::Dev::Corpus::Audit qw(excess ledger);
use Kataron::Dev::Corpus::Requirements qw(compare);
use Kataron::Dev::Corpus::Runner;
use Kataron::Dev::Corpus::Source qw(replace_once);
use Kataron::Dev::Corpus::Libraries;
use Kataron::Dev::Corpus::Scripts;
use Kataron::Dev::Corpus::Projects;
use Kataron::Dev::Corpus::Interfaces;
use Kataron::Dev::Corpus::Catalog;
use Kataron::Dev::Corpus::Editor;
use Kataron::Dev::Checkout;
use Kataron::Dev::Interpreter;

is_deeply [Kataron::Dev::Corpus::Audit::fields('a,"b,c","d""e",')], ['a','b,c','d"e',''], 'quoted CSV';
eval { Kataron::Dev::Corpus::Audit::fields('a,"b') };
like $@, qr/Malformed/, 'reject partial rows';
is scalar ledger(0)->@*, 298, 'all release ledgers';
ok scalar ledger(1)->@*, 'script ledger';
is scalar(excess({a=>3}, {a=>1})), 2, 'duplicate findings';
eval { replace_once('xx','x','y') };
like $@, qr/one occurrence/, 'ambiguous edits fail';
sub hints (@messages) {
    return {diagnostics => [map { +{file=>'/p/a', line=>1, column=>3, code=>'Unchecked',
        message=>"cannot verify argument 1 supports $_"} } @messages]};
}
my @rows = compare(hints(qw(a a b)), hints(qw(c a)), '/p', 'pkg');
is_deeply [map { $_->{state} } @rows], [qw(unchanged changed cleared)], 'match exact obligations before changes';
is $rows[1]{after}, 'c', 'added operation';
is $rows[0]{file}, 'a', 'relative source';
like $rows[1]{new_hints_on_line}, qr/supports c/, 'new nearby hint';
my $report = {errors=>0, files=>1, inferenceComplete=>0};
eval { Kataron::Dev::Corpus::Runner::validate($report, 0, ['a'], []) };
like $@, qr/Inference/, 'typed solver state independent of message';
my $seed = {kind=>'field', expected=>[[3,5,'UnknownField','unknown field count']], raw=>[]};
my $issue = {file=>'a.pm', severity=>'error', line=>3, column=>5,
             code=>'UnknownField', message=>'unknown field count'};
my $empty = {diagnostics=>[]};
my $broken = {diagnostics=>[$issue]};
my $verify = sub { Kataron::Dev::Corpus::Projects::verify_seed('a.pm', @_, $seed, 'typed') };
is $verify->($empty, $broken), 'detected', 'new failure at the seeded site';
eval { $verify->($broken, $broken) };
like $@, qr/expected/, 'an existing error cannot pass as detection';
eval { $verify->($empty, {diagnostics=>[{%$issue, column=>6}]}) };
like $@, qr/missing/, 'another error on the same line does not count';
eval { $verify->({diagnostics=>[{%$issue, file=>'b.pm'}]}, $broken) };
like $@, qr/unrelated diagnostic lost/, 'reject moving an error between modules';
eval { $verify->($empty, {diagnostics=>[{%$issue, severity=>'hint'}]}) };
like $@, qr/expected/, 'a hint cannot meet an error expectation';
eval { Kataron::Dev::Corpus::Projects::verify_seed('a.pm', $empty, $empty,
    {%$seed, expected=>[]}, 'typed') };
like $@, qr/missing boundary expectation/, 'a missed typed seed cannot become a passing case';
my $review = {outcome=>'unverified', code=>'Unchecked', diagnostic=>'cannot verify Num', prior_unchecked=>0};
my $check = sub (@messages) { Kataron::Dev::Corpus::Audit::verify_hints('a.pm:3:5', \@messages, $review) };
ok eval { $check->('cannot verify Num'); 1 }, 'reviewed uncertainty stays visible';
for my $messages ([], ['other'], [('cannot verify Num') x 2]) {
    eval { $check->(@$messages) };
    like $@, qr/expected/, 'missing, changed or duplicated hint fails';
}
eval { Kataron::Dev::Corpus::Audit::verify_hints('b', ['new'], {prior_unchecked=>0}) };
like $@, qr/New hint/, 'other sites still reject new hints';

{
    my $dir = File::Temp->newdir;
    my @paths = ("$dir/A.pm", "$dir/B.pm");
    my %included = map { $_ => 1 } @paths;
    write_file($_, 'broken') for @paths;
    my $case = {archive=>'pair', module=>'A.pm',
        repairs=>[['broken','fixed'],['broken','fixed','B.pm']]};
    my $report = sub {
        return {unchecked=>0, diagnostics=>[map { +{%$issue, file=>$_} }
            grep { read_file($_) eq 'broken' } @paths]};
    };
    my @states;
    my $record = sub ($file, $text, $result) {
        push @states, [$file,$text,scalar $result->{diagnostics}->@*];
    };
    my $apply = sub ($file, $text) {
        write_file($file, $text);
        my $next = $report->();
        $record->($file, $text, $next);
        return $next;
    };
    Kataron::Dev::Corpus::Projects::repair($case, $dir, \%included, $report->(), $apply, $record);
    is_deeply \@states, [
        [$paths[0],'fixed',1], [$paths[1],'fixed',0],
        [$paths[1],'broken',1], [$paths[0],'broken',2],
    ], 'replay repairs and restores in dependency order';
    is_deeply [map { read_file($_) } @paths], [qw(broken broken)], 'restore both original files';
    eval { Kataron::Dev::Corpus::Projects::repair($case, $dir, \%included,
        $report->(), sub { $empty }, $record) };
    like $@, qr/expected/, 'a repair cannot erase another module error';
}
done_testing;
