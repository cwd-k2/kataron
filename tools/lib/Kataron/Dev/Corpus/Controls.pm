package Kataron::Dev::Corpus::Controls;
use v5.36;
use Exporter 'import';
use Kataron::Dev::IO qw(read_file write_file same);
use Kataron::Dev::LSP;
use Kataron::Dev::Corpus::Source qw(dataset replace_once);
use Kataron::Dev::Corpus::Runner qw(check measure);
use Kataron::Dev::Corpus::Audit qw(errors excess coverage check_coverage);
our @EXPORT_OK = qw(guarded profiles annotation);

sub guarded ($args, $root, $files, $expected) {
    my %original;
    my $guards = dataset('guards');
    for my $file (@$files) {
        my $name = $file =~ s{^\Q$root\E/lib/}{}r;
        next unless $guards->{$name};
        my $text = $original{$file} = read_file($file);
        $text = replace_once($text, @$_) for $guards->{$name}->@*;
        write_file($file, $text);
    }
    die "Missing repair control\n" unless keys %original;
    my ($repaired, $stats) = measure($args, $files);
    write_file($_, $original{$_}) for keys %original;
    same(errors($repaired), +{}, 'repaired');
    check_coverage($expected, $repaired);
    return $stats;
}
# DBI's optional emulation layer installs a competing implementation.
sub profiles ($args, $root, $files, $raw, $out) {
    my $shim = "$root/lib/DBI/W32ODBC.pm";
    for my $label (qw(emulation core)) {
        my @group = grep { ($_ eq $shim) == ($label eq 'emulation') } @$files;
        my %include = map { $_ => 1 } @group;
        my ($profile, $stats) = measure($args, \@group);
        $out->{$label} = $stats;
        my $expected = errors($raw, sub ($d) { $d->{code} ne 'DuplicateDefinition' && $include{$d->{file}} });
        same(errors($profile), $expected, $label);
        $out->{guarded} = guarded($args, $root, \@group, coverage($profile)) if keys %$expected;
    }
}
sub calls ($args, $root, $case, $module, $expected, $out) {
    my $client = "$root/client.pl";
    my $call = join '::', $case->@{qw(package method)};
    my ($good, $bad) = map { "use Kataron; my \$value: $case->{result} = $call($_);\n" } $case->@{qw(valid invalid)};
    my $issue;
    for my $source ($good, $bad) {
        write_file($client, $source);
        my $report = check($args->{binary}, [$module, $client]);
        same(errors($report, sub ($d) { $d->{file} ne $client }), $expected, $module);
        my @calls = grep { $_->{file} eq $client } $report->{diagnostics}->@*;
        same([map { [$_->{code}, $_->{line}] } @calls], $source eq $bad ? [[$case->{negative},1]] : [], $call);
        $issue = $calls[0];
        $out->{module_unchecked} = $report->{unchecked} if $source eq $good;
    }
    return unless $args->{lsp};
    my $diagnostic = [$issue->{code}, $issue->{line}-1, $issue->{column}-1];
    write_file($client, $good);
    Kataron::Dev::LSP::session($args->{binary}, "$root", sub ($server, $caps) {
        for my $version (1..3) {
            $server->edit($client, $version, $version == 2 ? $bad : $good);
            $server->published($client, $version, $version == 2 ? [$diagnostic] : [], 1);
        }
    });
    $out->{lsp} = 'matched CLI and cleared after repair';
}
sub annotation ($args, $root, $case, $files, $raw, $out) {
    my $module = Kataron::Dev::Corpus::Source::module_path($case, $root);
    my $source = read_file($module);
    $source =~ s/^(package\s+\Q$case->{package}\E(?:\s+[0-9._]+)?;)/$1 use Kataron;/m or die "Missing package $module\n";
    my $typed = replace_once($source, $case->{original}, $case->{annotated});
    write_file($module, $typed);
    my ($updated, $stats) = measure($args, $files);
    $out->{typed} = $stats;
    same(errors($updated), errors($raw), $module);
    check_coverage(coverage($raw), $updated);
    my @signature = grep { $_->{file} eq $module && $_->{name} eq $case->{method} } $updated->{types}->@*;
    die "Missing contract $module\n" unless @signature == 1 && $signature[0]{type} !~ /Unchecked/
        && $signature[0]{type} =~ / -> \Q$case->{result}\E$/;
    $out->{signature} = $signature[0]{type};
    my $expected = errors($raw, sub ($d) { $d->{file} eq $module });
    calls($args, $root, $case, $module, $expected, $out);
    my $other = $case->{result} eq 'Int' ? 'Str' : 'Int';
    my $broken = $case->{annotated} =~ s/\): \Q$case->{result}\E/): $other/gr;
    write_file($module, replace_once($typed, $case->{annotated}, $broken));
    my $observed = errors(check($args->{binary}, [$module]));
    my @added = excess($observed, $expected);
    die "Missed incorrect return contract $module\n" if excess($expected, $observed) || !@added ||
        grep { $_->[3] ne 'TypeMismatch' || $_->[4] !~ /^return:/ } @added;
    $out->{controls} = 'valid caller accepted, bad argument and bad return rejected';
}
1;
