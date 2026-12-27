package Kataron::Dev::Sqitch;
use v5.36;
use Cwd qw(getcwd);
use File::Temp;
use JSON::PP qw(decode_json);
use Kataron::Dev::IO qw(checked write_file);

my $revision = 'b08e5c8a773ee4ab5ea4ab7cf6f7a16c55d6994e';

sub complete ($report) {
    return 0 unless ($report->{files} // 0) == 54
        && ($report->{errors} // -1) == 0 && ($report->{unchecked} // -1) == 0
        && ($report->{inferenceComplete} // 1);
    my $types = $report->{types};
    return ref $types eq 'ARRAY' && @$types
        && !grep { !length($_->{type} // '') || $_->{type} =~ /Any|Unchecked/ } @$types;
}

# Explicit acceptance command only. Export a pinned tree so the application
# tests cannot pick up local changes or write to the developer's checkout.
sub checkout ($options) {
    my $source = $options->{source} // die "Specify --source PATH to the local Sqitch repository\n";
    my $dir = File::Temp->newdir;
    checked('git', '-C', $source, 'archive', '--format=tar', "--output=$dir/src.tar", $revision);
    checked('tar', '-xf', "$dir/src.tar", '-C', "$dir");
    return $dir;
}

sub run ($options) {
    my $dir = checkout($options);
    my $root = getcwd();
    my $target = $ENV{CARGO_TARGET_DIR} // 'target';
    checked(qw(cargo build --locked --release --bin kataron --example bench_project));
    my @inputs = ("$dir/lib", "$dir/bin/sqitch");
    checked("$target/release/examples/bench_project", "$dir/lib/App/Sqitch/Command.pm",
        'has sqitch =>', 'has owner =>', @inputs);
    my $path = "$target/sqitch-strict.json";
    open my $fh, '-|', "$target/release/kataron", qw(check --strict --types --json --no-project-rules),
        @inputs or die "Cannot start checker: $!";
    my $json = do { local $/; <$fh> };
    my $passed = close $fh;
    write_file($path, $json);
    my $report = decode_json($json);
    say "Strict report $path, $report->{errors} errors including $report->{unchecked} unchecked";
    {
        local $ENV{LIVE_SQLITE_REQUIRED} = 'true';
        chdir $dir or die $!;
        my $status = system(qw(prove -lrv t));
        chdir $root or die $!;
        die "Sqitch application tests failed\n" if $status;
    }
    die "Sqitch strict acceptance failed, see $path\n" unless $passed && complete($report);
}
1;
