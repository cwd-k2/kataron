package Kataron::Perl::Syntax;
use v5.40;
use Kataron::Rules qw(add_fact);

# Bootstrap policy. These literal facts are available before name resolution.
BEGIN {
    add_fact('qualified list operators', [qw(hash_operand CORE::bless)]);
    add_fact('imported block handlers', [qw(handler_import Try::Tiny try catch)]);
}
1;
