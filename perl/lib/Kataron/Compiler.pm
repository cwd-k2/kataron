package Kataron::Compiler;
use v5.40;
use IPC::Open2 ();

# The filter asks for another chunk if Perl data markers are part of
# a string, POD or heredoc. Other nonzero statuses are compiler errors.
use constant MORE_SOURCE => 3;

sub compile_unit ($input, $file, @context) {
    my $bin = $ENV{KATARON_BIN} // 'kataron';
    local $?;
    local $SIG{PIPE} = 'IGNORE';
    my $pid = IPC::Open2::open2(my $out, my $in, $bin, 'perl-filter',
        $file, @context, grep { defined && !ref } @INC);
    binmode $in;
    binmode $out;
    my $sent = print {$in} $input;
    $sent = close($in) && $sent;
    local $/;
    my $perl = <$out>;
    close $out;
    my $done = waitpid($pid, 0) == $pid;
    return undef if $done && $sent && $? == (MORE_SOURCE << 8);
    $done && $? == 0 && $sent
        or die "Kataron: compilation failed for $file\n";
    return $perl;
}

1;
