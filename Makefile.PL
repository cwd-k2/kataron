use v5.40;
use Config;
use ExtUtils::MakeMaker;

my $magic = $] >= 5.045006 && $Config{usevaluemagic} && $Config{taint_support};
my %modules = map {
    my $target = $_ =~ s{^lib/}{\$(INST_LIB)/}r;
    $_ => $target;
} glob 'lib/*.pm lib/Kataron/*.pm';

WriteMakefile(
    PM => \%modules,
    NAME => 'Kataron',
    VERSION_FROM => 'lib/Kataron.pm',
    ABSTRACT => 'Type contracts for Perl subroutines and values',
    AUTHOR => 'cwd-k2',
    LICENSE => 'mit',
    MIN_PERL_VERSION => 'v5.40.0',
    DEFINE => $magic ? '-DKATARON_MAGIC' : '',
    depend => { 'Kataron$(OBJ_EXT)' => join(' ', 'syntax/scan.c', 'syntax/scan.h', sort glob 'xs/*.h') },
    ($magic ? () : (test => { TESTS => 't/direct.t t/orders.t t/phases.t t/rules.t' })),
    TEST_REQUIRES => { 'Test::More' => 0 },
);
