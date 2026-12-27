package Kataron::Dev::Sqitch::Adoption;
use v5.36;
use Cwd qw(getcwd abs_path);
use JSON::PP qw(decode_json);
use Kataron::Dev::Sqitch;
use Kataron::Dev::IO qw(read_file write_file checked same json);

my $class = 'App::Sqitch::Plan::LineList';
my $owner = 'lib/App/Sqitch/Plan';
my $list = "$owner/LineList";
my $plan = "$owner.pm";

sub check ($binary, $stage, $want, @opts) {
    return inspect($binary, $stage, $want, '--baseline-moves', @opts);
}

sub inspect ($binary, $stage, $want, @opts) {
    open my $fh, '-|', $binary, qw(check --no-project-rules --json --types),
        @opts, qw(lib bin/sqitch) or die "$stage: $!";
    local $/;
    my $bytes = <$fh>;
    close $fh;
    die "$stage: unexpected exit ($?)\n" unless $? == ($want << 8);
    my $report = decode_json($bytes);
    die "$stage: incomplete solve\n" unless $report->{inferenceComplete} // 1;
    my $count = -f "$list.pt" ? 55 : 54;
    die "$stage: unexpected input set\n" unless $report->{files} == $count;
    say "$stage: $count files, $report->{errors} blocking, $report->{unchecked} unchecked overall";
    return $report;
}

sub errors ($report) {
    return grep { $_->{severity} eq 'error' } $report->{diagnostics}->@*;
}

sub one_error ($report, $file, $code, $message) {
    my @failures = errors($report);
    die "Expected $code in $file matching $message\n" unless @failures == 1
        && $failures[0]{file} eq abs_path($file) && $failures[0]{code} eq $code
        && $failures[0]{message} =~ $message;
}

sub application_tests () {
    checked(qw(prove -l t/linelist.t t/plan.t));
}

sub guard () {
    my $body = read_file($plan);
    my $call = 'App::Sqitch::Plan::LineList->new(@{ shift->_plan->{lines} }),';
    my $guard = <<'PERL';
        use feature 'isa';
        return App::Sqitch::Plan::LineList->new(
            map {
                $_ isa App::Sqitch::Plan::Line
                    ? $_
                    : die "Unexpected entry in plan lines"
            } @{ shift->_plan->{lines} }
        );
PERL
    $body =~ s/^ +\Q$call\E\n/$guard/m or die "Unexpected plan reader\n";
    write_file($plan, $body);
    # Exercise the rejecting path in the actual lazy default, without
    # relying on the implementation of the planner's constructor.
    checked($^X, '-Ilib', '-MApp::Sqitch::Plan', '-e', <<'PERL');
my $plan = bless +{ _plan => +{ lines => ['bad'] } }, 'App::Sqitch::Plan';
eval { $plan->_lines };
die "Bad entry was not rejected: $@" unless $@ =~ /Unexpected entry in plan lines/;
PERL
}

sub review_guard ($before, $after) {
    # A changed statement must be reviewed. Do not roll any fresh finding
    # into the reference file used for the subsequent contract stages.
    my @known = grep { $_->{file} eq abs_path($plan) && $_->{line} >= 85 && $_->{line} <= 92 }
        $before->{diagnostics}->@*;
    my @changed = errors($after);
    die "Unexpected diagnostic count in changed declaration\n" unless @known == 3 && @changed == 3;
    for my $i (0..2) {
        my ($old, $new) = ($known[$i], $changed[$i]);
        same([@$new{qw(file code message)}], [@$old{qw(file code message)}], "guard finding $i");
        die "Unexpected guard site\n" unless $new->{line} == (85, 87, 96)[$i];
    }
    same(scalar $before->{diagnostics}->@*, scalar $after->{diagnostics}->@*, 'guard coverage');
}

sub experiment ($binary, $contract) {
    my $source = read_file("$list.pm");
    my @subs = $contract =~ /^(sub \w+.*;\n)/mg;
    my ($header) = $contract =~ /\A(.*?)^sub /ms;
    my %methods = map { /^sub (\w+)/; $1 => $_ } @subs;
    same([sort keys %methods], [qw(append count index_of insert_at item_at items new)], 'method set');
    my $plain = check($binary, 'original', 1);
    write_file('original.json', json($plain));
    application_tests();
    my @original = qw(--baseline original.json);
    write_file("$list.pt", "package $class;\n$methods{count}");
    check($binary, 'count', 0, @original, '--strict-sub', "${class}::count");
    write_file("$list.pt", $contract);
    my @strict = ('--strict-path', "$list.pm", '--strict-path', "$list.pt");
    one_error(check($binary, 'unvalidated caller', 1, @original, @strict),
        $plan, 'Unchecked', qr/argument 2 of new: cannot verify/);
    unlink "$list.pt" or die $!;
    guard();
    my $exact = inspect($binary, 'exact positions', 1, @original);
    my $review = check($binary, 'review changed reader', 1, @original);
    review_guard($plain, $review);
    die "Moved findings not recovered\n" unless $exact->{errors} > $review->{errors};
    write_file('reviewed.json', json($review));
    my @selected = qw(--baseline reviewed.json);
    my $types = $header;
    for my $step ([qw(new count)], [qw(items item_at index_of)], [qw(append insert_at)]) {
        for my $name (@$step) {
            $types .= $methods{$name};
            push @selected, '--strict-sub', "${class}::$name";
        }
        write_file("$list.pt", $types);
        check($binary, join(' ', @$step), 0, @selected);
        application_tests();
    }
    same($types, $contract, 'all declarations installed');
    push @selected, @strict;
    my $final = check($binary, 'entire module', 0, @selected);
    my @public = grep { $_->{file} eq abs_path("$list.pm") && exists $methods{$_->{name}} }
        $final->{types}->@*;
    same([sort map { $_->{name} } @public], [sort keys %methods], 'implementation methods');
    die "Incomplete public types\n" if grep { $_->{type} =~ /Any|Unchecked|Unknown/ } @public;
    my $valid = read_file($plan);
    my $bad = $valid =~ s/LineList->new\(\n/LineList->new('bad',\n/r;
    write_file($plan, $bad);
    my $caller = check($binary, 'wrong caller', 1, @selected);
    my @changed = errors($caller);
    same([sort map { $_->{code} } @changed], [qw(TypeMismatch Unchecked Unchecked Unchecked)], 'changed reader');
    my ($mismatch) = grep { $_->{code} eq 'TypeMismatch' } @changed;
    die "Caller error missing\n" unless $mismatch->{file} eq abs_path($plan)
        && $mismatch->{message} =~ /argument 2 of new/;
    write_file($plan, $valid);
    $bad = $source =~ s/scalar \@\{ shift->\{list\} \}/'bad'/r;
    write_file("$list.pm", $bad);
    one_error(check($binary, 'wrong implementation', 1, @selected), "$list.pm", 'TypeMismatch', qr/return/);
    write_file("$list.pm", $source);
    same(check($binary, 'repaired', 0, @selected), $final, 'full repaired report');
    application_tests();
}

sub run ($options) {
    my $dir = Kataron::Dev::Sqitch::checkout($options);
    my $target = $ENV{CARGO_TARGET_DIR} // 'target';
    checked(qw(cargo build --locked --release --bin kataron));
    my $binary = abs_path("$target/release/kataron");
    my $contract = read_file('tools/bench/sqitch/LineList.pt');
    my $root = getcwd();
    chdir $dir or die $!;
    my $ok = eval { experiment($binary, $contract); 1 };
    my $error = $@;
    chdir $root or die $!;
    die $error unless $ok;
}
1;
