package Kataron::Dev::RuntimeTests;
use v5.36;
use Config;
use Cwd qw(getcwd);
use Kataron::Dev::TestDeps ();
use Kataron::Dev::IO qw(checked);

# Run from the distribution directory. The locked prefix is only visible
# during the native suite, never during Makefile.PL or the portable build.
sub suite ($perl, $lib = undef) {
    my $native = defined $lib ? 1 : 0;
    local %ENV = %ENV;
    delete @ENV{qw(PERL5OPT PERL5LIB HARNESS_PERL MOUSE_PUREPERL PERL_MM_OPT PERL_MB_OPT)};
    $ENV{KATARON_PORTABLE} = !$native;
    $ENV{PATH} = ($perl =~ s{/[^/]+$}{}r) . $Config{path_sep} . $ENV{PATH};
    checked($perl, 'Makefile.PL');
    checked('make');
    checked($perl, '-Mblib', '-e', q{require Kataron;
        die "Unexpected XS backend\n" if !!defined(&Kataron::Magic::native) != shift;
    }, $native);
    if ($native) {
        $ENV{PERL5LIB} = $lib;
        $ENV{KATARON_REQUIRE_FRAMEWORKS} = 1;
    }
    checked('make', 'test');
}

sub run ($options) {
    my $root = getcwd();
    my $lib = Kataron::Dev::TestDeps::prepare($root, $options->{archives});
    local $ENV{KATARON_BIN} = $ENV{KATARON_BIN} // "$root/target/debug/kataron";
    chdir 'perl' or die $!;
    suite("$root/local/perl/bin/perl", $lib);
}

# Called only inside a disposable checkout. Never reuse XS objects across ABIs.
sub verify ($root) {
    my $lib = Kataron::Dev::TestDeps::prepare($root);
    local $ENV{HARNESS_OPTIONS} = "j" . ($ENV{JOBS} // 4);
    local $ENV{KATARON_NO_ELISION} = 0;
    local $ENV{CARGO_TARGET_DIR} = "$root/target/hooks";
    local $ENV{CARGO_PROFILE_DEV_DEBUG} = 0;
    local $ENV{KATARON_BIN} = "$ENV{CARGO_TARGET_DIR}/debug/kataron";
    checked(qw(cargo build --locked --no-default-features --bin kataron));
    chdir 'perl' or die $!;
    suite($^X);
    checked('make', 'realclean');
    suite("$root/local/perl/bin/perl", $lib);
}
1;
