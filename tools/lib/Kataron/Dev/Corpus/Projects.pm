package Kataron::Dev::Corpus::Projects;
use v5.36;
use File::Basename qw(basename);
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file json same);
use Kataron::Dev::LSP;
use Kataron::Dev::Corpus::Source qw(dataset extract replace_once);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors excess key compare_types coverage check_coverage);

# Only a new conversion at the reviewed operand counts. Keep the full
# multiset so unrelated Unchecked messages or duplicates cannot substitute.
sub conversions ($report) {
    my %out;
    for my $d ($report->{diagnostics}->@*) {
        next unless $d->{severity} eq 'hint' && $d->{code} eq 'Unchecked'
            && $d->{message} =~ / may stringify /;
        $out{key($d->@{qw(file line column message)})}++;
    }
    return \%out;
}
sub check_conversions ($path, $clean, $edited, $expected, $label) {
    my %want;
    $want{key($path, @$_)}++ for @$expected;
    my %added;
    $added{key(@$_)}++ for excess(conversions($edited), conversions($clean));
    same(\%added, \%want, "$label conversions");
}

# A seed must change the judgment at the intended use. Another error on
# the same line, or a diagnostic already present before the edit, cannot pass.
sub verify_seed ($path, $clean, $broken, $seed, $mode) {
    my $want = $mode eq 'raw' ? $seed->{raw} // $seed->{expected} : $seed->{expected};
    my %remove = map { $_ => 1 } ($seed->{replaces} // [])->@*;
    my $label = "$path $mode $seed->{kind}";
    die "$label: missing boundary expectation\n" unless $seed->{expected}->@*;
    my $baseline = errors($clean, sub ($d) {
        !($d->{file} eq $path && $remove{$d->{line}})
    });
    my $actual = errors($broken);
    my @added = excess($actual, $baseline);
    my @lost = excess($baseline, $actual);
    die "$label: unrelated diagnostic lost @{$lost[0]}\n" if @lost;
    die "$label: expected " . json($want) . ", got " . json(\@added) . "\n"
        if @added != @$want;
    for my $expected (@$want) {
        my ($line, $column, $code, $prefix) = @$expected;
        my $match = key($path, $line, $column, $code, $prefix);
        my ($index) = grep { index(key($added[$_]->@*), $match) == 0 } 0..$#added;
        die "$label: missing @$expected in ".json(\@added)."\n" unless defined $index;
        splice @added, $index, 1;
    }
    if ($mode eq 'raw' && !@$want) {
        my $hints = $seed->{conversions} // [];
        check_conversions($path, $clean, $broken, $hints, $label);
        return 'conversion hint' if @$hints;
    }
    return @$want ? 'detected' : 'not detected';
}

# A module edit can republish diagnostics for other open documents.
# Use the next query as a barrier and compare the complete visible state.
sub publish ($server, $open, $file, $text, $report) {
    my $uri = Kataron::Dev::LSP::uri($file);
    my $version = ++$open->{$uri}{version};
    delete $open->{$uri}{issues};
    $server->edit($file, $version, $text);
    $server->request('textDocument/documentSymbol', {textDocument => {uri => $uri}}, sub ($message) {
        return unless ($message->{method} // '') eq 'textDocument/publishDiagnostics';
        my $p = $message->{params};
        my $doc = $open->{$p->{uri}} // return;
        same($p->{version}, $doc->{version}, $p->{uri});
        $doc->{issues} = [map {
            my ($start, $end) = $_->{range}->@{qw(start end)};
            [$_->@{qw(code message severity)}, $start->@{qw(line character)}, $end->@{qw(line character)}]
        } $p->{diagnostics}->@*];
    });
    my %expected;
    for my $d ($report->{diagnostics}->@*) {
        push $expected{Kataron::Dev::LSP::uri($d->{file})}->@*, [
            $d->@{qw(code message)}, $d->{severity} eq 'hint' ? 4 : 1,
            map { $_-1 } $d->@{qw(line column endLine endColumn)}
        ];
    }
    for my $key (keys %$open) {
        same($open->{$key}{issues}, $expected{$key} // [], "LSP $key");
    }
}

sub observe ($case, $root, $mode, $report) {
    for my $probe ($case->{observations}->@*) {
        my ($line, $name, $raw, $typed, $file) = @$probe;
        my $path = "$root/" . ($file // $case->{module});
        my $want = $mode eq 'typed' ? $typed // $raw : $raw;
        my @got = map { $_->{type} } grep {
            $_->{file} eq $path && $_->{line} == $line && $_->{name} eq $name
        } $report->{types}->@*;
        same(\@got, [$want], "$mode $path $line $name");
    }
}

# Repair one module at a time. Each intermediate state must retain the
# errors in the other modules. Undo in reverse order for the editor replay.
sub repair ($case, $root, $included, $clean, $analyze, $record) {
    my %edits;
    for my $change ($case->{repairs}->@*) {
        my ($old, $new, $rel) = @$change;
        my $file = "$root/" . ($rel // $case->{module});
        die "Missing repair source $file\n" unless $included->{$file};
        push $edits{$file}->@*, [$old, $new];
    }
    my $report = $clean;
    my @undo;
    for my $file (sort keys %edits) {
        my $text = read_file($file);
        push @undo, [$file, $text, $report];
        $text = replace_once($text, @$_) for $edits{$file}->@*;
        my $remaining = errors($report, sub ($d) { $d->{file} ne $file });
        $report = $analyze->($file, $text);
        same(errors($report), $remaining, "$file repair");
    }
    same(errors($report), {}, "$case->{archive} repairs");
    for my $previous (reverse @undo) {
        write_file($previous->[0], $previous->[1]);
        $record->(@$previous);
    }
    return $report->{unchecked};
}

sub exercise ($options, $case) {
    my $root = File::Temp->newdir;
    my $files = extract($case, $root, $options->{archives});
    same(scalar @$files, $case->{files}, $case->{archive});
    if (defined $case->{client}) {
        my $client = "$root/client.pl";
        die "Client would shadow upstream source
" if -e $client;
        write_file($client, $case->{client});
        push @$files, $client;
    }
    my %included = map { $_ => 1 } @$files;
    for my $rel ($case->{extra}->@*, $case->{module}, map { $_->{file} // () } $case->{seeds}->@*) {
        die "Missing source $rel\n" unless $included{"$root/$rel"};
    }
    my $path = "$root/$case->{module}";
    my $raw = read_file($path);
    my ($old, $header) = $case->{boundary}->@*;
    my ($name) = $header =~ /^sub (\w+)\(/ or die "Missing boundary\n";
    # Preserve line numbers across the two versions of the module.
    my $typed = replace_once($raw, $old, $header . ("\n" x ($old =~ tr/\n//)));
    my %expected;
    for my $issue ($case->{errors}->@*) {
        my $file = "$root/" . ($issue->[4] // $case->{module});
        $expected{key($file, @$issue[0..3])}++;
    }
    my %out = (archive => basename($case->{archive}), group => $case->{group}, files => scalar @$files);
    my ($original, @edits);
    my $record = sub ($file, $text, $report) {
        push @edits, [$file, $text, {diagnostics => $report->{diagnostics}}];
    };
    my $analyze = sub ($file, $text) {
        write_file($file, $text);
        my $report = check($options->{binary}, $files);
        check_coverage(coverage($original), $report) if $original;
        $record->($file, $text, $report);
        return $report;
    };
    my %plain_client;
    for my $mode (qw(raw typed)) {
        my $text = $mode eq 'raw' ? $raw : $typed;
        my $clean = $analyze->($path, $text);
        same(errors($clean), \%expected, "$path $mode");
        same(conversions($clean), {}, "$path $mode unexpected conversion");
        observe($case, $root, $mode, $clean);
        $original //= $clean;
        my @sigs = map { $_->{type} }
            grep { $_->{file} eq $path && $_->{name} eq $name } $clean->{types}->@*;
        die "Missing or ambiguous $name\n" unless @sigs == 1;
        same($sigs[0], $case->{signature}, $name) if $mode eq 'typed';
        my $row = $out{$mode} = { signature => $sigs[0], errors => $clean->{errors},
                                  unchecked => $clean->{unchecked} };
        if ($options->{baseline}) {
            my $before = check($options->{baseline}, $files);
            check_coverage(coverage($before), $clean);
            $row->{baseline} = compare_types($before, $clean);
        }
        for my $seed ($case->{seeds}->@*) {
            my $file = "$root/" . ($seed->{file} // $case->{module});
            my $source = read_file($file);
            my $edit = replace_once($source, $seed->{edit}->@*);
            if ($mode eq 'raw' && defined $seed->{control}) {
                my $valid = replace_once($source, $seed->{edit}[0], $seed->{control});
                my $control = $analyze->($file, $valid);
                same(errors($control), errors($clean), "$file control");
                check_conversions($file, $clean, $control, [], "$file control");
                $row->{controls}++;
                write_file($file, $source);
                $record->($file, $source, $clean);
            }
            my $broken = $analyze->($file, $edit);
            $row->{seeds}{$seed->{kind}} = verify_seed($file, $clean, $broken, $seed, $mode);
            # Keep the broken client open while removing and restoring the
            # provider contract. Only the provider buffer changes here.
            if (defined $case->{client}) {
                if ($mode eq 'raw') {
                    $plain_client{$seed->{kind}} = errors($broken);
                } else {
                    my $removed = $analyze->($path, $raw);
                    same(errors($removed), $plain_client{$seed->{kind}}, "$file removal");
                    my $restored = $analyze->($path, $typed);
                    same(errors($restored), errors($broken), "$file restoration");
                }
            }
            write_file($file, $source);
            $record->($file, $source, $clean);
        }
        $row->{repair_hints} = repair($case, $root, \%included, $clean, $analyze, $record)
            if $clean->{errors};
    }
    # Replay unsaved buffers over the original files. Reading the edited
    # module from disk instead of the open document must fail the comparison.
    write_file($path, $raw);
    $record->($path, $raw, $original);
    Kataron::Dev::LSP::session($options->{binary}, "$root", sub ($server, $caps) {
        my %open;
        publish($server, \%open, @$_) for @edits;
    });
    $out{edits} = scalar @edits;
    return \%out;
}

sub run ($options) {
    for my $case (dataset('projects')->@*) {
        say json(exercise($options, $case));
    }
}
1;
