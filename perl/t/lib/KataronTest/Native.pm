package KataronTest::Native;
use KataronTest::Compiler;
use v5.40;
use Config;
# Re-enter a test once through the public compiler. The emitted unit loads
# the native runtime before the original test imports are evaluated.
sub import ($class, @flags) {
    return if defined &Kataron::Magic::native;
    $ENV{PERL5LIB}=join $Config{path_sep}, 'blib/lib','blib/arch',($ENV{PERL5LIB}//());
    $ENV{PATH} = "$Config{bin}$Config{path_sep}$ENV{PATH}";
    exec $ENV{KATARON_BIN}, "run", "--native", @flags, $0 or die "cannot run $ENV{KATARON_BIN}: $!";
}
1;
