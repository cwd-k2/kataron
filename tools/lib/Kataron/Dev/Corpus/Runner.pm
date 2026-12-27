package Kataron::Dev::Corpus::Runner;
use v5.36;
use File::Temp;
use JSON::PP qw(decode_json);
use POSIX qw(WNOHANG);
use List::Util qw(max);
use Time::HiRes qw(clock_gettime CLOCK_MONOTONIC usleep);
use Exporter 'import';
our @EXPORT_OK = qw(check measure);

# Linux exposes the child's peak RSS while it runs. Missing observations
# stay null. Parsing the report must not affect checker timings or peak RSS.
sub sample ($pid) {
    open my $fh, '<', "/proc/$pid/status" or return undef;
    while (<$fh>) { return 0 + $1 if /^VmHWM:\s+(\d+)/ }
    return undef;
}
sub invoke ($binary, $files, $include, $rules = undef, @policy) {
    my $output = File::Temp->new;
    my @flags = map { "-I$_" } @$include;
    push @flags, '--rules', $rules if defined $rules;
    my $start = clock_gettime(CLOCK_MONOTONIC);
    my $pid = fork // die "fork: $!";
    unless ($pid) {
        open STDOUT, '>&', $output or die $!;
        exec $binary, qw(check --no-project-rules --json --types), @policy, @flags, @$files or die $!;
    }
    my $peak;
    while (1) {
        my $sample = sample($pid);
        $peak = $sample if defined $sample && $sample > ($peak // 0);
        my $done = waitpid $pid, WNOHANG;
        die "waitpid: $!" if $done < 0;
        last if $done;
        usleep(500);
    }
    my $status = $?;
    my $ms = 1000 * (clock_gettime(CLOCK_MONOTONIC) - $start);
    die "Checker failed ($status)\n" unless $status == 0 || $status == 256;
    seek $output, 0, 0 or die $!;
    local $/;
    my $bytes = <$output>;
    return ($bytes, $status >> 8, 0+sprintf('%.1f', $ms), $peak);
}
sub validate ($report, $exit, $files, $interfaces) {
    die "Incomplete corpus\n" unless $report->{files} == @$files + @$interfaces;
    for my $path (@$interfaces) {
        die "Missing interface $path\n" unless grep { $_->{file} eq $path } $report->{types}->@*;
    }
    die "Inconsistent exit status\n" unless $exit == ($report->{errors} > 0);
    die "Inference exhausted\n" unless $report->{inferenceComplete} // 1;
    return $report;
}
sub check ($binary, $files, $interfaces = [], $include = [], $rules = undef, @policy) {
    my ($bytes, $exit) = invoke($binary, $files, $include, $rules, @policy);
    return validate(decode_json($bytes), $exit, $files, $interfaces);
}
sub measure ($options, $files) {
    my (@times, @rss, $first, $status);
    for (1 .. $options->{runs}) {
        my ($bytes, $exit, $ms, $peak) = invoke($options->{binary}, $files, []);
        $first //= $bytes;
        $status //= $exit;
        die "Inconsistent analysis\n" if $bytes ne $first || $exit != $status;
        push @times, $ms;
        push @rss, $peak if defined $peak;
    }
    @times = sort { $a <=> $b } @times;
    my $report = validate(decode_json($first), $status, $files, []);
    my @hints = grep { $_->{code} eq 'Unchecked' } $report->{diagnostics}->@*;
    my $types = $report->{types};
    return ($report, +{
        unresolved_methods => scalar(grep { $_->{message} =~ /^unresolved method / } @hints),
        unverified_calls => scalar(grep { $_->{message} =~ /^cannot verify argument .* supports / } @hints),
        conditional => scalar(grep { $_->{requiresCalls} && $_->{requiresCalls}->@* } @$types),
        result_paths => scalar(grep { $_->{resultPath} } @$types),
        declarations => scalar @$types,
        partial => scalar(grep { $_->{type} =~ /Unchecked/ } @$types),
        errors => $report->{errors}, unchecked => $report->{unchecked},
        median_ms => ($times[int($#times/2)] + $times[int(@times/2)]) / 2,
        peak_kib => @rss ? max(@rss) : undef,
    });
}
1;
