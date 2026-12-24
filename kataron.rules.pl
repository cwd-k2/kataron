use v5.40;
use lib 'example/extension';
use Kataron::Rules qw(write_rules);
use Local::Objects ();
use Local::Rules ();
use Local::Reach ();
use Local::Leaves ();
use Local::Printable ();
use Local::Effects ();

write_rules($ARGV[0] // 'kataron.rules.json');
