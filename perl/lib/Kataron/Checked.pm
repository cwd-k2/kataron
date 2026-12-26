package Kataron::Checked;
use v5.40;
use Kataron::Compiler ();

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

sub enable ($caller, @flags) {
    my ($pkg, $file, $line) = @$caller;
    my $mode = mode(@flags);
    my $backend = !defined(&Kataron::Magic::native) ? 'portable'
                : ${^GLOBAL_PHASE} eq 'START' ? 'native' : 'late';
    my $id = ++$unit;
    my ($perl, $input);
    while (1) {
        my $marker = Kataron::_remaining($input);
        $perl = Kataron::Compiler::compile_unit($input, $file, $pkg, $line, $id, $mode, $backend, $marker);
        last if defined $perl;
        die "Kataron: unexpected end of source for $file\n" if $marker < 0;
    }
    $perl = $input if $mode eq 'check';
    die "Kataron: missing runtime output for $file\n" unless length $perl || $mode eq 'check';
    Kataron::_replace($perl);
    return $mode ne 'check';
}
1;
