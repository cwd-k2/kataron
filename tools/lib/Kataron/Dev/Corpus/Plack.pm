package Kataron::Dev::Corpus::Plack;
use v5.36;
use Cwd qw(abs_path);
use Kataron::Dev::Bundle qw(inventory);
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

# Promote two anonymous PSGI handlers into contract-bearing entry points.
# Preserve their bodies and their original positions in the upstream table.
sub handler_boundaries ($binary, $root, $files, $before) {
    my $name = 'lib/Plack/Test/Suite.pm';
    my $path = "$root/$name";
    my $source = read_file($path);
    my @names = qw(seekable_input content_on_get);
    my $defs = '';
    my $edited = $source =~ s{^        sub (\{\n            my \$req = Plack::Request->new\(shift\);.*?\n        \})}{
        my $body = $1;
        my $handler = shift @names or die "Unexpected handler";
        $body =~ s/^        //mg;
        $defs .= "sub $handler $body\n\n";
        "        \\&$handler"
    }gmser;
    die "Missing PSGI callback" if @names;
    $edited = replace_once($edited, 'our @TEST = (', $defs . 'our @TEST = (');
    write_file($path, $edited);
    push @$files, install($root, 'lib/Plack/Test/Suite.pt', <<'PT');
package Plack::Test::Suite;
use PSGI::Buffered qw(Environment Response);
sub seekable_input($env: Environment): Response;
sub content_on_get($env: Environment): Response;
PT
    my $unsafe = check($binary, $files);
    same($unsafe->{errors}, 1, 'nullable response body');
    die "Missing response diagnostic" unless grep {
        $_->{file} eq $path && $_->{code} eq 'TypeMismatch' && $_->{message} =~ /Str \| Undef/
    } $unsafe->{diagnostics}->@*;
    write_file($path, replace_once($edited, '[ $req->content ]', q{[ $req->content // die "missing request body" ]}));
    my $safe = check($binary, $files);
    same($safe->{errors}, 0, 'guarded response body');
    # Compare multisets across moved lines. In particular, the old read
    # and seek obligations on psgi.input must still be reported.
    my $remaining = sub ($report, $original) {
        my %seen;
        for my $d ($report->{diagnostics}->@*) {
            next if $original && $d->{file} eq $path && ($d->{line} == 660 || $d->{line} == 672)
                && $d->{message} =~ /^argument 2 of new:/;
            $seen{key($d->@{qw(file code message)})}++;
        }
        return \%seen;
    };
    same($safe->{unchecked}, $before->{unchecked} - 2, 'two constructor obligations resolved');
    same($remaining->($safe, 0), $remaining->($before, 1), 'other caller obligations');
    checked($^X, "-I$root/lib", 'tools/bench/plack/handlers.pl');
    unlink pop @$files or die $!;
    write_file($path, $source);
    same(check($binary, $files), $before, 'handler rollback');
    say "Named PSGI callbacks: $safe->{errors} errors, $safe->{unchecked} unchecked";
}

# Change only the extracted copy. Keep both runs against the same contracts
# and require full recovery of diagnostics and symbols after restoration.
sub file_length ($binary, $root, $files, $paired) {
    my $path = "$root/lib/Plack/Util.pm";
    my $source = read_file($path);
    my $guard = <<'PERL';
my $size = -s $body;
        return unless defined $size;
        my $position = tell($body);
        return if $position < 0;
        return $size - $position;
PERL
    chomp $guard;
    write_file($path, replace_once($source, 'return (-s $body) - tell($body);', $guard));
    my $fixed = check($binary, $files);
    same($fixed->{errors}, 0, 'guarded file length');
    same($fixed->{unchecked}, $paired->{unchecked}, 'no displaced file length obligation');
    checked($^X, "-I$root/lib", '-MPlack::Util', '-MFile::Temp', '-e', <<'PERL');
use strict;
use warnings;
my $fh = File::Temp->new;
print {$fh} "abcdef" or die $!;
seek($fh, 2, 0) or die $!;
die unless Plack::Util::content_length($fh) == 4;
seek($fh, 6, 0) or die $!;
die unless Plack::Util::content_length($fh) == 0;
die unless Plack::Util::content_length(['ab', 'c']) == 3;
die if defined Plack::Util::content_length(undef);
PERL
    handler_boundaries($binary, $root, $files, $fixed);
    write_file($path, $source);
    same(check($binary, $files), $paired, 'file length rollback');
    say "Guarded file length: $fixed->{errors} errors, $fixed->{unchecked} unchecked";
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
    file_length($binary, $root, $files, $paired);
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
        ['app.psgi', 'ParcelDesk::build(+{})', 'ParcelDesk::build(1)'],
        ['lib/ParcelDesk.pm', '[$status, $headers,', '["oops", $headers,'],
        ['lib/ParcelDesk.pm', "'Cache-Control', 'no-store'", "'Cache-Control', []"],
        ['lib/ParcelDesk.pm', 'handle($ledger, shift)', 'handle($ledger, +{})', 'MissingField', 4],
    ]);
    push @sources, map { install($root, $_) } qw(
        lib/DBI.pt lib/DBI/db.pt lib/DBI/st.pt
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

    # Exercise the very same application without its narrower library
    # declarations. Only mutate this temporary copy, never the checkout.
    my $profiles = inventory();
    my $lib = abs_path('ext/lib');
    my @installed;
    for my $profile (qw(Web Database)) {
        for my $file ($profiles->{$profile}{interfaces}->@*) {
            next if $file eq 'Plack/Middleware/ContentLength.pt';
            push @installed, "$lib/$file";
            my $local = "$root/lib/$file";
            unlink $local or die "$local: $!" if -f $local;
        }
    }
    @sources = grep { -f } @sources;
    local $ENV{PERL5LIB} = $lib;
    my $journal = 'lib/ParcelDesk/Journal.pm';
    verify_client($binary, $root, \@sources, [
        [$journal, 'RaiseError => 1', 'RaiseError => []'],
        [$journal, 'prepare(\'SELECT path FROM events ORDER BY seq\')', 'prepare(42)'],
        [$journal, '$ledger->{$id} = "$state"', '$ledger->{$id} = $state'],
        ['lib/ParcelDesk.pm', "'Cache-Control', 'no-store'", "'Cache-Control', []"],
    ], \@installed);
}

sub verify_client ($binary, $root, $sources, $faults, $installed = []) {
    my $analyze = sub { check($binary, $sources, $installed) };
    my $clean = $analyze->();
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
        my $report = $analyze->();
        my @errors = grep { $_->{file} eq $path && $_->{code} eq ($code // 'TypeMismatch') }
            $report->{diagnostics}->@*;
        same(scalar @errors, $count // 1, "detect $new");
        write_file($path, $good);
        same($analyze->(), $clean, 'application repair');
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
    checked($^X, "-I$lib/lib", "-Itools/lib", "tools/bench/plack/profiles.pl", "$lib/lib");
    checked($^X, "-I$lib/lib", "-I$app/lib", 'tools/bench/plack/service.pl');
}
1;
