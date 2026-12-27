package Kataron::Dev::Layout;
use v5.36;
use File::Basename qw(dirname);
use File::Spec;
use Kataron::Dev::IO qw(capture read_file);
my %root = map { $_ => 1 } qw(.gitignore Cargo.lock Cargo.toml LICENSE README.md mise.toml);
my %owners = map { $_ => 1 } qw(.github src perl editors ext example tests docs tools);
sub problem ($path) {
    my ($owner, $rest) = split '/', $path, 2;
    return $root{$owner} ? undef : 'unowned root file' unless defined $rest;
    return 'unowned top-level directory' unless $owners{$owner};
    return 'only documentation deployment belongs in Actions'
        if $path =~ m{^\.github/workflows/} && $rest ne 'workflows/docs.yml';
    return 'generated output or downloaded archive' if
        $path =~ m{/(?:target|blib|node_modules|__pycache__|\.ruff_cache|\.venv)/|\.(?:vsix|pyc|o|so|tar|gz|xz)$};
    return 'rules belong with examples and fixtures' if $path =~ /\.rules\.json$/ && $path !~ m{^(?:example|tests/fixtures)/};
    return 'unowned extension' if $owner eq 'ext' && $rest !~ m{^(?:README\.md|profiles\.json|lib/.+\.pt|syntax/.+\.pm|stdlib/.+\.(?:pt|pm)|models/.+\.json)$};
    return 'data belongs with ext or test fixtures' if $owner eq 'src' && $path =~ /\.(?:pt|json)$/;
    return 'development tooling belongs in tools' if $path =~ m{^(?:src|perl/lib|perl/xs)/.*\.(?:py|sh|csv)$};
    return 'put Rust suites under tests/<area> and helpers under tests/common' if
        $owner eq 'tests' && $rest =~ /\.rs$/ && $rest !~ m{^\w+/(?:\w+/)?\w+\.rs$};
    return 'group Perl integration tests by area' if $path =~ m{^perl/t/integration/[^/]+\.t$};
    return 'unowned Rust source' if $path =~ /\.rs$/ && $owner !~ /^(?:src|tests|tools)$/;
    return 'unowned development file' if $owner eq 'tools' &&
        $rest !~ m{^(?:README\.md|deps/perl\.lock|hooks/pre-(?:commit|push)|bin/[\w-]+|lib/Kataron/Dev/.+\.pm|t/.+\.t|bench/.+\.(?:json|csv|pl|rs|pt)|docs/.+\.yml|examples/.+\.pl)$};
    return undef;
}

sub check_suites ($targets) {
    my %files;
    for my $file (split /\0/, capture(qw(git ls-files -z --), 'tests/*.rs')) {
        $files{$file} = $file =~ m{/main\.rs$} ? read_file($file) : '';
    }
    return suite_errors($targets, \%files);
}

# Cargo does not discover a suite below tests/<area> automatically.
# Check the entry points and the one level of sibling modules we use.
sub suite_errors ($targets, $files) {
    my %entries;
    my @errors;
    for my $target (@$targets) {
        next unless grep { $_ eq 'test' } $target->{kind}->@*;
        my $path = File::Spec->abs2rel($target->{src_path});
        $path =~ tr{\\}{/};
        $entries{$path} = $target->{name};
        push @errors, "$path: missing or untracked test target" unless exists $files->{$path};
    }
    for my $file (sort keys %$files) {
        next if $file =~ m{^tests/common/};
        if ($file =~ m{^(tests/\w+/\w+)/(\w+)\.rs$} && $2 ne 'main') {
            my ($main, $part) = ("$1/main.rs", $2);
            push @errors, "$file: missing mod $part in $main"
                unless exists $files->{$main} && $files->{$main} =~ /^mod \Q$part\E;/m;
            next;
        }
        next unless $file =~ m{^tests/\w+/(\w+)(?:/main)?\.rs$};
        push @errors, "$file: register [[test]] named $1 in Cargo.toml"
            unless ($entries{$file} // '') eq $1;
    }
    return @errors;
}

sub inputs ($file, $source) {
    my @inputs;
    while ($source =~ /\binclude(?:_str|_bytes)?!\s*\(\s*"([^"]+)"/g) {
        my $target = $1;
        my @parts = split '/', dirname($file);
        for my $part (split '/', $target) {
            next if $part eq '.' || !length $part;
            if ($part eq '..' && @parts && $parts[-1] ne '..') { pop @parts }
            else { push @parts, $part }
        }
        push @inputs, $target =~ m{^/} ? $target : join('/', @parts);
    }
    return @inputs;
}
sub run ($args) {
    my %tracked = map { $_ => 1 } split /\0/, capture(qw(git ls-files -z));
    my (@errors, %embedded);
    for my $file (sort keys %tracked) {
        my $why = problem($file);
        push @errors, "$file: $why" if $why;
        next unless $file =~ m{^src/.+\.rs$} && $file !~ m{/tests(?:/|\.rs$)};
        for my $target (inputs($file, read_file($file))) {
            push @errors, "$file: invalid production input $target" unless $tracked{$target}
                && $target =~ m{^(?:src|ext/(?:models|stdlib|syntax)|perl)/};
            if ($target =~ m{^ext/(?:models|stdlib)/}) {
                push @errors, "$file: only models may embed API data" unless $file =~ m{^src/models/src/};
                $embedded{$target} = 1;
            }
            if ($target =~ m{^ext/syntax/}) {
                push @errors, "$file: only syntax may embed parser policy" unless $file =~ m{^src/syntax/src/};
                $embedded{$target} = 1;
            }
            push @errors, "$file: only emit may embed Perl code" if $target =~ m{^perl/} && $file !~ m{^src/emit/src/};
        }
    }
    # The authoring module is lowered by the operators command. Only
    # the checked literal artifact is embedded in the analysis binary.
    my $source = 'ext/stdlib/Kataron/Operations.pm';
    push @errors, "missing $source" if $embedded{'ext/models/type-operators.json'} && !$tracked{$source};
    $embedded{$source} = 1 if $embedded{'ext/models/type-operators.json'};
    push @errors, "$_: unbundled model" for grep { m{^ext/(?:models|stdlib|syntax)/} && !$embedded{$_} } sort keys %tracked;
    die join("\n", @errors, '') if @errors;
}
1;
