package KataronTest::Process;
use v5.40;
use File::Temp;
use IPC::Open3;

# File-backed streams allow arbitrary stderr/stdout order and concurrent
# children without depending on pipe capacity or a platform-specific select.
sub start ($input, @command) {
    my ($in, $out, $err) = map { File::Temp->new } 1..3;
    binmode $_ for $in, $out, $err;
    print {$in} $input or die $!;
    seek $in, 0, 0 or die $!;
    my $pid = open3('<&'.fileno($in), '>&'.fileno($out), '>&'.fileno($err), @command);
    return [$pid, $out, $err];
}
sub finish ($job) {
    my ($pid, @files) = @$job;
    waitpid($pid, 0) == $pid or die "waitpid: $!";
    my $status = $?;
    local $/;
    return [$status, map { seek($_, 0, 0) or die $!; scalar readline($_) } @files];
}
sub run (@args) { finish(start(@args)) }
1;
