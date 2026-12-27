package Kataron::Dev::Corpus::Plack;
use v5.36;
use File::Path qw(make_path);
use File::Temp;
use Kataron::Dev::IO qw(checked json read_file same write_file);
use Kataron::Dev::Corpus::Source qw(dataset extract replace_once);
use Kataron::Dev::Corpus::Replay qw(replay);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors key);

my $app = 'example/parcel';
my $profile = 'lib/PSGI/Buffered.pt';
my $request = 'lib/Plack/Request.pt';
my $util = 'lib/Plack/Util.pt';

sub install ($root, $path, $text = undef) {
    my $dest = "$root/$path";
    make_path($dest =~ s{/[^/]+$}{}r);
    write_file($dest, $text // read_file("$app/$path"));
    return $dest;
}

sub library ($args, $root) {
    my ($case) = grep { $_->{package} eq 'Plack::Util' } dataset('releases')->@*;
    my $files = extract($case, $root, $args->{archives});
    same(scalar @$files, 70, 'Plack source coverage');
    my $binary = $args->{binary};
    my $before = check($binary, $files);
    my $base = "$root/before.json";
    write_file($base, json($before));
    say "Plain library: $before->{errors} errors, $before->{unchecked} unchecked";
    my @strict;
    my $verify = sub ($label, $text, $package) {
        push @strict, map { ('--strict-sub', "${package}::$_") } $text =~ /^sub (\w+)/mg;
        my $report = check($binary, $files);
        same(errors($report), errors($before), "$label existing errors");
        say "$label: $report->{unchecked} unchecked overall";
        return $report;
    };
    my $helpers = read_file("$app/$util");
    my ($constants, $functions) = $helpers =~ /\A(.*?)(^sub class_to_file.*)\z/ms or die "Missing utilities\n";
    my $pt = install($root, $util, $constants);
    push @$files, $pt;
    $verify->('Constants', $constants, 'Plack::Util');
    checked($binary, 'check', '--no-project-rules', '--baseline', $base, @strict, "$root/lib");
    push @$files, install($root, $profile);
    my $contract = read_file("$app/$request");
    my ($new, $readers) = $contract =~ /\A(.*?)(^sub method.*)\z/ms or die "Missing readers\n";
    my $req = install($root, $request, $new);
    push @$files, $req;
    $verify->('Constructor', $new, 'Plack::Request');
    write_file($req, $contract);
    $verify->('Readers', $readers, 'Plack::Request');
    write_file($pt, $helpers);
    my $paired = $verify->('Utilities', $functions, 'Plack::Util');

    # Count each new caller obligation without accepting it in a baseline.
    # Any change to this list requires inspecting the paired source.
    my $identity = sub ($d) { key($d->@{qw(file line column endLine endColumn code message)}) };
    my %old;
    $old{$identity->($_)}++ for $before->{diagnostics}->@*;
    my @added = grep { ($old{$identity->($_)} //= 0)-- <= 0 } $paired->{diagnostics}->@*;
    my @sites = sort map { substr($_->{file},length("$root/lib/")).":$_->{line}" } @added;
    same(\@sites, [qw(Plack/Handler/Apache1.pm:16 Plack/Handler/Apache2.pm:24
        Plack/Runner.pm:181 Plack/Test/Suite.pm:660 Plack/Test/Suite.pm:672
        Plack/Util.pm:158 Plack/Util.pm:159)], 'unverified callers');
    say "Additional caller obligations: ", scalar @sites;
    # Strict bodies must be clean even with the original findings present.
    # The one definite error belongs to an unrelated file-size query.
    same(scalar @strict, 42, 'twenty-one strict selectors');
    my $scoped = check($binary, $files, [], [], undef, @strict);
    same($scoped->{errors}, $before->{errors}, 'no additional strict errors');
    my $adoption = check($binary, $files, [], [], undef, '--baseline', $base, @strict);
    same($adoption->{errors}, scalar @sites, 'new blockers against original baseline');
    my $module = "$root/lib/Plack/Request.pm";
    my $original = read_file($module);
    write_file($module, replace_once($original, 'sub method      { $_[0]->env->{REQUEST_METHOD} }',
        'sub method      { $_[0]->env->{REQUEST_METHDO} }'));
    my $wrong = check($binary, $files);
    die "Missed getter typo\n" unless grep { $_->{file} eq $module && $_->{code} eq 'UnknownField'
        && $_->{message} =~ /REQUEST_METHDO/ } $wrong->{diagnostics}->@*;
    write_file($module, $original);
    same(check($binary, $files), $paired, 'library repair');
    unlink $_ or die $! for splice @$files, 70;
    same(check($binary, $files), $before, 'library rollback');
}

sub application ($args, $root) {
    my $binary = $args->{binary};
    my @sources = map { install($root, $_) } qw(app.psgi lib/ParcelDesk.pm);
    my $raw = check($binary, \@sources);
    say "Plain application: $raw->{errors} errors, $raw->{unchecked} unchecked";
    push @sources, map { install($root, $_) }
        ($profile, $request, $util, 'lib/Plack/Middleware/Head.pt');
    my $imports = check($binary, \@sources);
    say "Library contracts only: $imports->{errors} errors, $imports->{unchecked} unchecked";
    my $client = 'lib/ParcelDesk.pt';
    my $contract = read_file("$app/$client");
    my $edges = $contract =~ s/^sub handle.*\n//mr;
    push @sources, install($root, $client, $edges);
    my $boundary = check($binary, \@sources);
    same($boundary->{errors}, 0, 'factory and response contracts');
    say "Factory and response: $boundary->{unchecked} unchecked";
    write_file($sources[-1], $contract);
    verify_client($binary, $root, \@sources, [
        ['app.psgi', 'ParcelDesk::build({})', 'ParcelDesk::build(1)'],
        ['lib/ParcelDesk.pm', '[$status, $headers,', '["oops", $headers,'],
        ['lib/ParcelDesk.pm', "'Cache-Control', 'no-store'", "'Cache-Control', []"],
        ['lib/ParcelDesk.pm', 'handle($ledger, shift)', 'handle($ledger, {})', 'MissingField', 4],
    ]);
    push @sources, map { install($root, $_) } qw(
        service.psgi bin/relay.pl lib/HTTP/Tiny.pt lib/PSGI/Writer.pt lib/PSGI/Streaming.pt
        lib/ParcelDesk/Feed.pm lib/ParcelDesk/Feed.pt lib/ParcelDesk/Relay.pm
        lib/ParcelDesk/Relay.pt lib/ParcelDesk/Journal.pm lib/ParcelDesk/Journal.pt
    );
    my $feed = 'lib/ParcelDesk/Feed.pm';
    verify_client($binary, $root, \@sources, [
        [$feed, 'write($line)', 'write(42)'],
        [$feed, q{], $in];}, q{], 7];}],
        [$feed, "'psgi.streaming'", "'psgi.streamng'", 'UnknownField'],
        ['lib/ParcelDesk/Relay.pm', 'max_redirect => 0', 'max_redirect => "bad"'],
        ['service.psgi', 'Feed::build($dir)', 'Feed::build(123)'],
    ]);
}

sub verify_client ($binary, $root, $sources, $faults) {
    my $clean = check($binary, $sources);
    checked($binary, qw(check --no-project-rules --strict), "$root");
    die "Incomplete client types\n" if grep { $_->{type} =~ /Any|Unchecked|Unknown/ } $clean->{types}->@*;
    say "Strict application: $clean->{files} files, ", scalar $clean->{types}->@*, " declarations";
    my @edits;
    for my $fault (@$faults) {
        my ($relative, $old, $new, $code, $count) = @$fault;
        my $path = "$root/$relative";
        my $good = read_file($path);
        my $bad = replace_once($good, $old, $new);
        write_file($path, $bad);
        my $report = check($binary, $sources);
        my @errors = grep { $_->{file} eq $path && $_->{code} eq ($code // 'TypeMismatch') }
            $report->{diagnostics}->@*;
        same(scalar @errors, $count // 1, "detect $new");
        write_file($path, $good);
        same(check($binary, $sources), $clean, 'application repair');
        push @edits, [$path,$good,$clean], [$path,$bad,$report], [$path,$good,$clean];
    }
    replay($binary, "$root", \@edits);
    say "Client faults and repairs matched the live editor";
}

sub run ($args) {
    my $lib = File::Temp->newdir;
    library($args, "$lib");
    application($args, File::Temp->newdir);
    checked($^X, "-I$lib/lib", "-I$app/lib", 'tools/bench/plack/requests.pl');
    checked($^X, "-I$lib/lib", "-I$app/lib", 'tools/bench/plack/service.pl');
}
1;
