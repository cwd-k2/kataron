package Kataron::Dev::Corpus::Accessors;
use v5.36;
use File::Temp;
use Kataron::Dev::Corpus::Source qw(dataset extract replace_once);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors key coverage check_coverage);
use Kataron::Dev::Corpus::Replay qw(replay);
use Kataron::Dev::IO qw(read_file write_file checked same json);

# Keep this opt-in comparison independent of the ordinary Perl score.
# Check the complete error set on each edit. Restore the original sources
# before replay so only open buffers can supply the modified evidence.
sub exercise ($options, $case, $scenario) {
    my $root = File::Temp->newdir;
    my $files = extract($case, $root, $options->{archives});
    same(scalar @$files, 2, $case->{archive});
    my %initial = map { $_ => read_file($_) } @$files;
    my $rules = "$root/kataron.rules.json";
    my $binary = $options->{binary};
    my $plain = check($binary, $files);
    checked($^X, '-Iperl/lib', 'tools/bench/corpus/accessors.pl', $rules);
    my @edits;
    my $declarations = coverage($plain);
    my $apply = sub ($file, $source, $expected) {
        write_file($file, $source);
        my $report = check($binary, $files, [], [], $rules);
        check_coverage($declarations, $report);
        my %want;
        $want{key(@$_)}++ for @$expected;
        same(errors($report), \%want, "$file edit ".(1+@edits));
        push @edits, [$file, $source, +{diagnostics => $report->{diagnostics}}];
        return $report;
    };
    $scenario->($apply, $plain, "$root", $case);
    write_file($_, $initial{$_}) for @$files;
    replay($binary, "$root", \@edits);
    say json(+{archive=>$case->{archive}, files=>scalar @$files, edits=>scalar @edits});
}

sub csv ($apply, $plain, $root, $case) {
    my $file = "$root/$case->{module}";
    my $src = read_file($file);
    my @prior = map { [$file, @$_] } $case->{errors}->@*;
    my %base = map { key(@$_) => 1 } @prior;
    same(errors($plain), \%base, 'CSV without provider');
    my ($seed) = grep { $_->{kind} eq 'result' } $case->{seeds}->@*;
    my $write = sub ($type) {
        return [@prior,
            [$file,184,25,'TypeMismatch',"argument 2 of columns: expected Int, got $type"],
            [$file,213,22,'TypeMismatch',"argument 2 of columns: expected ArrayRef<Int>, got ArrayRef<$type>"]];
    };
    $apply->($file, $src, $write->('Num'));
    $apply->($file, replace_once($src, $seed->{edit}->@*), $write->('ArrayRef<Never> | Num'));
    my $good = replace_once($src, $seed->{edit}[0], '? int($in) : int($in - 1)');
    my $bad = replace_once($good, '? int($in)', '? []');
    $apply->($file, $good, \@prior);
    $apply->($file, $bad, $write->('ArrayRef<Never> | Int'));
    $apply->($file, replace_once($bad, 'hasrw columns', 'other columns'), \@prior);
    $apply->($file, $bad, $write->('ArrayRef<Never> | Int'));
    $apply->($file, $good, \@prior);
}

sub parsed_argv ($apply, $plain, $root, $case) {
    my ($module, $caller) = map { "$root/$_" } $case->{only}->@*;
    my ($src, $client) = map { read_file($_) } $module, $caller;
    my $replace = sub ($value) { replace_once($client, '$hints->{novalue}', $value) };
    my $good = $replace->(q{[map { $_ } ('alpha', 'beta')]});
    my $bad = $replace->(q{[map { [] } ('alpha', 'beta')]});
    my $issue = sub ($col, $want, $got) {
        [[$caller, 30, $col, 'TypeMismatch', "argument 2 of hints_novalue: expected $want, got $got"]]
    };
    my $wrong = $issue->(40, 'Str', 'ArrayRef<Never>');
    my $verify = sub ($report, $type) {
        my @found = map { $_->{type} } grep {
            $_->{file} eq $caller && $_->{line} == 27 && $_->{name} eq '$parsed_argv'
        } $report->{types}->@*;
        same(\@found, [$type], 'caller receiver');
    };
    same(errors($plain), +{}, 'ParsedArgv without provider');
    $verify->($plain, 'Unchecked');
    $apply->($module, $src, []);
    $verify->($apply->($caller, $client, []), 'Object<MooseX::App::ParsedArgv>');
    $apply->($caller, $good, []);
    $apply->($caller, $bad, $wrong);
    my $removed = $apply->($module, replace_once($src, "has 'hints_novalue'", "gone 'hints_novalue'"), []);
    my @lost = grep { $_->{file} eq $caller && $_->{line} == 30 && $_->{code} eq 'Unchecked'
        && $_->{message} eq 'unresolved method hints_novalue' } $removed->{diagnostics}->@*;
    same(scalar @lost, 1, 'reader removed');
    $apply->($module, $src, $wrong);
    $apply->($caller, $replace->('[[]]'), $issue->(34, 'Str', 'ArrayRef<Never>'));
    $apply->($caller, $good, []);
    my $changed = $src;
    $changed =~ s/(has 'hints_novalue'[^;]*?isa\s*=> 'ArrayRef\[)Str\]/${1}Int]/ or die "Missing hint type\n";
    $apply->($module, $changed, $issue->(40, 'Int', 'Str'));
    $apply->($module, $src, []);
    my $direct = sub ($text) { replace_once($text, 'ParsedArgv->instance()', 'ParsedArgv->new()') };
    $apply->($caller, $direct->($bad), $wrong);
    $apply->($caller, $direct->($good), []);
}

sub run ($options) {
    my ($app) = grep { $_->{module} eq 'lib/App/CSV.pm' } dataset('projects')->@*;
    exercise($options, $app, \&csv);
    exercise($options, dataset('accessors'), \&parsed_argv);
}
1;
