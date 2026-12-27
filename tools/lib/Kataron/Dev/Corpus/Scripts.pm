package Kataron::Dev::Corpus::Scripts;
use v5.36;
use File::Temp;
use Kataron::Dev::IO qw(write_file same json);
use Kataron::Dev::Corpus::Source qw(dataset scripts replace_once);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors excess audit compare_types ledger);

sub annotated ($source, $edit, $raw, $analyze) {
    my ($old, $header) = @$edit;
    my ($name, $params) = $header =~ /^sub (\w+)\((.*?)\)/ or die "Bad annotation\n";
    my $run = sub ($text) { $analyze->(replace_once($source, $old, $text)) };
    my $updated = $run->($header);
    my $expected = errors($raw);
    same(errors($updated), $expected, $name);
    my @sigs = grep { $_->{name} eq $name } $updated->{types}->@*;
    die "Incomplete $name\n" unless @sigs == 1 && $sigs[0]{type} !~ /Unchecked/;
    my $args = join ', ', ('[]') x ($params =~ tr/$/$/);
    my $bad = errors($run->("$name($args); $header"));
    die "Missed bad argument for $name\n" if excess($expected, $bad) ||
        !grep { $_->[3] eq 'TypeMismatch' && index($_->[4], $name) >= 0 } excess($bad, $expected);
    my $wrong = errors($run->($header =~ s/\): (?:Str|Int)/): ArrayRef<Int>/gr));
    die "Missed wrong return for $name\n" unless
        grep { $_->[3] eq 'TypeMismatch' && $_->[4] =~ /^return:/ } excess($wrong, $expected);
    return +{function => $name, signature => $sigs[0]{type}, unchecked => $updated->{unchecked}};
}
sub guard ($text, $raw, $analyze) {
    my $pattern = qr/\bunpack\s*(?:\("(?:V|Q<)"\s*,\s*\$b\)|"[Cv]", \$b|"(?:v|V|Q<)",\s+peekAtOffset\(.*?\)(?=;))/;
    my $edits = $text =~ s/($pattern)/(scalar($1) \/\/ die "short read")/g;
    die "Field readers changed\n" unless $edits == 11;
    my $before = $raw;
    my $test = sub ($limit, $lines = undef) {
        my $after = $analyze->($text);
        die "Guard regression\n" if excess(errors($after), errors($before)) ||
            $after->{errors} > $limit || $after->{unchecked} > $before->{unchecked};
        if ($lines) {
            my %removed = map { $_->[1] => 1 } excess(errors($before), errors($after));
            same([map { 0+$_ } sort keys %removed], $lines, 'guard sites');
        }
        $before = $after;
        return $after->{errors};
    };
    my $reads = $test->($raw->{errors} - 40);
    my $site = 'my ($offset, $size) = findCentralDirectoryOffset($fh);';
    $text = replace_once($text, $site, $site.' return () unless defined $offset && defined $size;');
    my $directory = $test->(69, [5697,5698]);
    my $locator = 'unpack "Q<", substr($buffer,  8, 8)';
    $text = replace_once($text, $locator, "scalar($locator) // die \"short locator\"");
    my $final = $test->(67, [5843,5848,5851]);
    return +{edits => $edits+2, after_reads => $reads, after_directory => $directory,
            errors => $final, unchecked => $before->{unchecked}};
}
sub run ($options) {
    my $annotations = dataset('annotations');
    my %total;
    scripts($options->{archives}, sub ($release, $name, $text) {
        my $dir = File::Temp->newdir;
        my $path = "$dir/$name";
        my $analyze = sub ($source) {
            write_file($path, $source);
            return check($options->{binary}, [$path]);
        };
        my $raw = $analyze->($text);
        audit($dir, $name, $raw, 1);
        die "Parser error: $name\n" if grep { $_->{code} eq 'Syntax' } $raw->{diagnostics}->@*;
        my %item = (release => $release, name => $name, lines => scalar(split /\n/, $text, -1) - ($text =~ /\n\z/ ? 1 : 0),
                    errors => $raw->{errors}, unchecked => $raw->{unchecked}, symbols => scalar $raw->{types}->@*);
        $total{$_} += $item{$_} for qw(lines errors unchecked symbols);
        if ($options->{baseline}) {
            my $old = check($options->{baseline}, [$path]);
            $item{baseline} = compare_types($old, $raw);
            $item{added} = scalar excess(errors($raw), errors($old));
            $item{removed} = scalar excess(errors($old), errors($raw));
        }
        if ($name eq 'zipdetails') {
            $item{guarded} = guard($text, $raw, $analyze);
            $total{removed} = $raw->{errors} - $item{guarded}{errors};
        }
        $item{typed} = annotated($text, $annotations->{$name}, $raw, $analyze) if $annotations->{$name};
        say json(\%item);
    });
    die "Unmatched script ledger\n" unless $total{errors} == ledger(1)->@*;
    die "Incomplete scripts\n" unless $total{lines} == 25194 && $total{symbols} >= 4006;
    die "Script regression\n" if $total{unchecked} > 1450 || $total{errors} - $total{removed} > 92;
}
1;
