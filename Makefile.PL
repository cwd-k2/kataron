use v5.45.6;
use Config;
die "Kataron requires Perl configured with -Dusevaluemagic and taint support (see docs/magic.md)\n"
    unless $Config{usevaluemagic} && $Config{taint_support};
use ExtUtils::MakeMaker;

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
    MIN_PERL_VERSION => 'v5.45.6',
    depend => { 'Kataron$(OBJ_EXT)' => 'xs/code.h xs/proof.h xs/pads.h xs/value.h xs/contracts.h' },
    TEST_REQUIRES => { 'Test::More' => 0 },
);
