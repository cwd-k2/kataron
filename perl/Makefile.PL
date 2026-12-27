use v5.40;
use Config;
use ExtUtils::MakeMaker;
use File::Find qw(find);

my $magic = !$ENV{KATARON_PORTABLE} && $] >= 5.045006 && $Config{usevaluemagic} && $Config{taint_support};
my $scanner = '../src/syntax/native';
my @headers = sort glob "$scanner/*.h";

# Limit the installation to modules, including nested runtime packages.
my %modules;
find(+{ no_chdir => 1, wanted => sub {
    return unless /\.pm\z/ && -f;
    $modules{$_} = s{^lib/}{\$(INST_LIB)/}r;
}}, 'lib');

my @tests;
find(+{ no_chdir => 1, wanted => sub {
    return unless /\.t\z/ && -f;
    return if !$magic && m{^t/native/};
    push @tests, $_;
}}, 't');

WriteMakefile(
    PM => \%modules,
    INC => "-I$scanner",
    OBJECT => '$(BASEEXT)$(OBJ_EXT) scan$(OBJ_EXT)',
    NAME => 'Kataron',
    VERSION_FROM => 'lib/Kataron.pm',
    ABSTRACT => 'Type contracts for Perl subroutines and values',
    AUTHOR => 'cwd-k2',
    LICENSE => 'mit',
    MIN_PERL_VERSION => 'v5.40.0',
    DEFINE => $magic ? '-DKATARON_MAGIC' : '',
    depend => +{
        'Kataron.c' => join(' ', sort glob('xs/*.xsi')),
        'Kataron$(OBJ_EXT)' => join(' ', @headers, sort glob('xs/*.h xs/magic/*.h')),
        'scan$(OBJ_EXT)' => join(' ', @headers),
    },
    test => +{ TESTS => join(' ', sort @tests) },
    TEST_REQUIRES => +{ 'Test::More' => 0 },
);

sub MY::postamble {
    return <<"MAKE";
scan\$(OBJ_EXT): $scanner/scan.c
	\$(CCCMD) \$(CCCDLFLAGS) $scanner/scan.c
MAKE
}
