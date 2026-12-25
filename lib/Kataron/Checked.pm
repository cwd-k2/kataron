package Kataron::Checked;
use v5.40;
use IPC::Open2 ();

# Only explicit imports enter the shared compiler. Feed it the actual
# unread bytes, never reopen or re-execute the script.
my $unit = 0;
sub mode (@flags) {
    my %flag;
    for my $flag (@flags) {
        die "Kataron: unknown flag '$flag'\n" unless $flag eq ':check' || $flag eq ':runtime';
        $flag{$flag} = 1;
    }
    return 'check' unless $flag{':runtime'};
    return $flag{':check'} ? 'both' : 'runtime';
}

sub compile_unit ($input, $file, @context) {
    my $bin = $ENV{KATARON_CHECK_BIN} // 'kataron-check';
    local $?;
    local $SIG{PIPE} = 'IGNORE';
    my $pid = IPC::Open2::open2(my $out, my $in, $bin, '--perl-filter',
        $file, @context, grep { defined && !ref } @INC);
    binmode $in;
    binmode $out;
    my $sent = print {$in} $input;
    $sent = close($in) && $sent;
    local $/;
    my $perl = <$out>;
    close $out;
    waitpid($pid, 0) == $pid && $? == 0 && $sent
        or die "Kataron: compilation failed for $file\n";
    return $perl;
}

sub enable ($caller, @flags) {
    my ($pkg, $file, $line) = @$caller;
    my $mode = mode(@flags);
    my $backend = !defined(&Kataron::Magic::native) ? 'portable'
                : ${^GLOBAL_PHASE} eq 'START' ? 'native' : 'late';
    my $perl = compile_unit(scalar Kataron::_remaining(), $file, $pkg, $line, ++$unit, $mode, $backend);
    return 0 if $mode eq 'check';
    die "Kataron: missing runtime output for $file\n" unless length $perl;
    Kataron::_replace($perl);
    return 1;
}
1;
