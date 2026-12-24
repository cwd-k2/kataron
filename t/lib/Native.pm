package Native;
use v5.40;
use Config;
# Re-enter a test once through the public compiler. The emitted unit loads
# the native runtime before the original test imports are evaluated.
sub import ($class, @flags) {
    return if defined &Kataron::Magic::native;
    $ENV{PERL5LIB}=join $Config{path_sep}, 'blib/lib','blib/arch',($ENV{PERL5LIB}//());
    $ENV{PATH} = "$Config{bin}$Config{path_sep}$ENV{PATH}";
    my $bin = $ENV{KATARON_CHECK_BIN} // 'target/debug/kataron-check';
    if (!exists $ENV{KATARON_CHECK_BIN} && !-x $bin) {
        require Test::More;
        Test::More::plan(skip_all => 'native compiler tests require cargo build');
    }
    exec $bin, '--native', '--run', @flags, $0 or die "cannot run $bin: $!";
}
1;
