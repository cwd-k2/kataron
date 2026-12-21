use v5.40;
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
    MIN_PERL_VERSION => 'v5.40',
    TEST_REQUIRES => { 'Test::More' => 0 },
);
