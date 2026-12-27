package Kataron::Dev::Layout;
use v5.36;
use File::Basename qw(dirname);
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
    return 'unowned extension' if $owner eq 'ext' && $rest !~ m{^(?:README\.md|profiles\.json|lib/.+\.pt|models/.+\.json)$};
    return 'data belongs with ext or test fixtures' if $owner eq 'src' && $path =~ /\.(?:pt|json)$/;
    return 'development tooling belongs in tools' if $path =~ m{^(?:src|perl/lib|perl/xs)/.*\.(?:py|sh|csv)$};
    return 'unowned Rust source' if $path =~ /\.rs$/ && $owner !~ /^(?:src|tests|tools)$/;
    return 'unowned development file' if $owner eq 'tools' &&
        $rest !~ m{^(?:README\.md|deps/perl\.lock|hooks/pre-(?:commit|push)|bin/[\w-]+|lib/Kataron/Dev/.+\.pm|t/.+\.t|bench/.+\.(?:json|csv|pl|rs|pt)|docs/.+\.yml|examples/.+\.pl)$};
    return undef;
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
                && $target =~ m{^(?:src|ext/models|perl)/};
            if ($target =~ m{^ext/models/}) {
                push @errors, "$file: only models may embed API data" unless $file =~ m{^src/models/src/};
                $embedded{$target} = 1;
            }
            push @errors, "$file: only emit may embed Perl code" if $target =~ m{^perl/} && $file !~ m{^src/emit/src/};
        }
    }
    push @errors, "$_: unbundled model" for grep { m{^ext/models/} && !$embedded{$_} } sort keys %tracked;
    die join("\n", @errors, '') if @errors;
}
1;
