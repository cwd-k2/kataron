package KataronTest::Compiler;
use v5.40;
use File::Spec;

sub import ($class) {
    my $bin = $ENV{KATARON_BIN} // File::Spec->rel2abs('../target/debug/kataron');
    if (!exists $ENV{KATARON_BIN} && !-x $bin) {
        require Test::More;
        Test::More::plan(skip_all => 'compiler tests require cargo build');
    }
    $ENV{KATARON_BIN} = $bin;
}
1;
