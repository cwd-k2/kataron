package Kataron::Dev::Architecture;
use v5.36;
use JSON::PP qw(decode_json);
use Kataron::Dev::Architecture::Runtime ();
use Kataron::Dev::Contract ();
use Kataron::Dev::Layout ();
use Kataron::Dev::IO qw(capture read_file);

my %allowed = (
    'kataron-tools' => [qw(kataron kataron-project kataron-emit kataron-lsp)],
    'kataron-lsp' => [qw(kataron kataron-project kataron-editor)],
    'kataron-editor' => ['kataron'],
    'kataron-emit' => ['kataron'],
    'kataron-project' => ['kataron'],
    'kataron' => [qw(kataron-logic kataron-models kataron-syntax kataron-types)],
    'kataron-models' => ['kataron-types'],
    'kataron-types' => ['kataron-logic'],
    'kataron-logic' => [],
    'kataron-syntax' => [],
);
sub violations ($pkg) {
    my $owner = $pkg->{name};
    return "$owner has no responsibility" unless exists $allowed{$owner};
    my %permitted = map { $_ => 1 } $allowed{$owner}->@*;
    my @issues;
    for my $dep ($pkg->{dependencies}->@*) {
        my $name = $dep->{name};
        push @issues, "$owner cannot depend on $name" if ($dep->{path} || exists $allowed{$name}) && !$permitted{$name};
        push @issues, "$owner must use kataron-lsp" if $name eq 'lsp-server'
            && $owner ne 'kataron-lsp' && ($dep->{kind} // '') ne 'dev';
        next unless $name eq 'kataron-lsp';
        my $alias = $dep->{rename} // $name;
        push @issues, "$owner must gate $name behind lsp" unless $owner eq 'kataron-tools'
            && $dep->{optional} && grep { $_ eq "dep:$alias" } @{$pkg->{features}{lsp} // []};
    }
    return @issues;
}
# Inspect the resolved normal/build graph. Dev dependencies are deliberately
# excluded because CLI integration tests speak the language-server protocol.
sub graph ($mode, $tree) {
    my %seen = map { $_ => 1 } $tree =~ /^([\w-]+) v/mg;
    my @errors;
    my $server = $mode ne 'cli';
    for my $name (qw(kataron-lsp kataron-editor lsp-server)) {
        push @errors, "$mode: unexpected reachability of $name" if !!$seen{$name} != $server;
    }
    push @errors, 'server depends on emitter' if $mode eq 'server' && $seen{'kataron-emit'};
    return @errors;
}
sub boundary ($file, $text) {
    return 'analysis and editor must not perform I/O' if $file =~ m{^src/(analysis|editor)/src/}
        && $text =~ /\bstd::(?:\{[^}]*?\b)?(?:fs|process)\b/;
    return 'lowering and type syntax cannot depend on checking or indexing' if
        $file =~ m{^src/analysis/src/(ir|signature)/} && $text =~ /\bcrate::(?:\{[^}]*?\b)?(?:workspace|check|index|rules)\b/;
    return 'analysis cannot depend on workspace scheduling' if $file =~ m{^src/analysis/src/(index|check|rules)/}
        && $text =~ /\bcrate::(?:\{[^}]*?\b)?workspace\b/;
    return 'emitter must consume analyzed contracts' if $file =~ m{^src/emit/src/} && $text =~ /\bsignature::|\bkataron::(?:\{[^}]*?\b)?signature\b/;
    return 'editor must stay protocol-independent' if $file =~ m{^src/editor/src/} && $text =~ /\b(?:lsp_server|serde_json)::/;
    return 'import inspection must not perform I/O' if $file eq 'src/project/src/imports.rs'
        && $text =~ /\bstd::(?:\{[^}]*?\b)?(?:fs|process)\b/;
    return 'edit decoding must be independent of project and session state' if
        $file =~ m{/session/buffers\.rs$} && $text =~ /\b(?:Connection|Workspace|Server|kataron_project)\b|\.sender\b/;
    return 'source updates must not publish or run analysis' if
        $file =~ m{/session/sources\.rs$} && $text =~ /\bConnection\b|\.sender\b|\.analysis\b|diagnostics::publish/;
    return 'watch registration must not publish diagnostics' if
        $file =~ m{/session/watches\.rs$} && $text =~ /publishDiagnostics|diagnostics::publish/;
    return undef;
}
sub run ($args) {
    Kataron::Dev::Contract::run(+{check => 1});
    my $metadata = decode_json(capture(qw(cargo metadata --locked --offline --no-deps --format-version 1)));
    my %packages = map { $_->{name} => $_ } $metadata->{packages}->@*;
    my @errors = map { violations($_) } values %packages;
    push @errors, Kataron::Dev::Layout::check_suites($packages{'kataron-tools'}{targets});
    push @errors, Kataron::Dev::Architecture::Runtime::violations();
    push @errors, "$_ missing from workspace" for grep { !$packages{$_} } keys %allowed;
    for my $mode (qw(cli default server)) {
        my $owner = $mode eq 'server' ? 'kataron-lsp' : 'kataron-tools';
        my @flags = $mode eq 'cli' ? ('--no-default-features') : ();
        my $tree = capture(qw(cargo tree --locked --edges), 'normal,build', qw(--prefix none --color never -p), $owner, @flags);
        push @errors, graph($mode, $tree);
    }
    for my $file (split /\0/, capture(qw(git ls-files -z --), 'src/*.rs')) {
        next if $file =~ m{/tests(?:/|\.rs$)};
        my $why = boundary($file, read_file($file));
        push @errors, "$file: $why" if $why;
    }
    die join("\n", sort(@errors), '') if @errors;
}
1;
