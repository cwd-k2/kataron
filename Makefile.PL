use v5.40;
use ExtUtils::MakeMaker;

WriteMakefile(
    NAME => 'Typist',
    VERSION_FROM => 'lib/Typist.pm',
    ABSTRACT => 'Type contracts for Perl subroutines and values',
    AUTHOR => 'cwd-k2',
    LICENSE => 'mit',
    MIN_PERL_VERSION => 'v5.40',
    TEST_REQUIRES => { 'Test::More' => 0 },
    PM => {
        'lib/Typist/Syntax.pm' => '$(INST_LIB)/Typist/Syntax.pm',
        'lib/Typist/Rules.pm' => '$(INST_LIB)/Typist/Rules.pm',
        'lib/Typist/Registry.pm' => '$(INST_LIB)/Typist/Registry.pm',
        'lib/Typist/Library.pm' => '$(INST_LIB)/Typist/Library.pm',
        'lib/Typist/Adapter.pm' => '$(INST_LIB)/Typist/Adapter.pm',
        'lib/Typist.pm'         => '$(INST_LIB)/Typist.pm',
        'lib/Typist/Data.pm'    => '$(INST_LIB)/Typist/Data.pm',
        'lib/Typist/Runtime.pm' => '$(INST_LIB)/Typist/Runtime.pm',
    },
);
