package Kataron::Dev::RuntimeTests;
use v5.36;
use Config;
use Kataron::Dev::IO qw(checked);

# Called only inside a disposable checkout. Never reuse XS objects across ABIs.
sub verify ($root) {
    my $magic = "$root/local/perl/bin/perl";
    local $ENV{HARNESS_OPTIONS} = "j" . ($ENV{JOBS} // 4);
    local $ENV{KATARON_NO_ELISION} = 0;
    die "Build the Magic interpreter with perl tools/bin/kataron-dev perl\n" unless -x $magic;
    local $ENV{CARGO_TARGET_DIR} = "$root/target/hooks";
    local $ENV{CARGO_PROFILE_DEV_DEBUG} = 0;
    local $ENV{KATARON_BIN} = "$ENV{CARGO_TARGET_DIR}/debug/kataron";
    checked(qw(cargo build --locked --no-default-features --bin kataron));
    chdir 'perl' or die $!;
    for my $native (0, 1) {
        my $perl = $native ? $magic : $^X;
        local $ENV{KATARON_PORTABLE} = !$native;
        local $ENV{PATH} = ($perl =~ s{/[^/]+$}{}r) . $Config{path_sep} . $ENV{PATH};
        checked($perl, 'Makefile.PL');
        checked("make");
        checked($perl, "-Mblib", "-e", q{require Kataron;
            die "Unexpected XS backend\n" if !!defined(&Kataron::Magic::native) != shift;
        }, $native);
        checked('make', 'test');
        checked('make', 'realclean');
    }
}
1;
