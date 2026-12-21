use v5.40;
use lib 'example/extension';
use Typist::Rules qw(write_rules);
use Local::Objects ();
use Local::Rules ();

write_rules($ARGV[0] // 'typist.rules.json');
