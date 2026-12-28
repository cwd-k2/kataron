use v5.40;
use Kataron;

# These predicates run in ordinary Perl arithmetic mode.
def Odd($n: Int): Prop = $n % 2 == 1;
def Eight($n: Int): Prop = $n == 8;
def negative: Odd(-3) = auto_prove();
def octal: Eight(010) = auto_prove();

say decide(Odd(-3)) && decide(Eight(010)) ? 'ok' : 'failed';
