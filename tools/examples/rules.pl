use v5.40;
use FindBin qw($RealBin);
use lib "$RealBin/../../perl/lib", "$RealBin/../../perl/blib/arch", "$RealBin/../../example/extension";
use Kataron::Rules qw(write_rules);
use Local::Objects ();
use Local::Rules ();
use Local::Reach ();
use Local::Leaves ();
use Local::Printable ();
use Local::Effects ();

write_rules($ARGV[0] // "$RealBin/../../example/extension/kataron.rules.json");
