package Example::Values;
use v5.40;
use Kataron;

my $points: Int = 21;
my $counter: ScalarRef<Int> = \$points;
my @scores: Array<Int> = ($points, $$counter);
my %totals: Hash<Int> = (blue => ($scores[0] // 0) + ($scores[1] // 0));

def Named = +{ name: Str };
def Scored = +{ points: Int };
# A missing note and a required but undefined rank are different.
def Team = Named & Scored & +{ note?: Str, rank: Int | Undef };
my $team: Team = +{ name => 'blue', points => ($totals{blue} // 0), rank => undef };
say "$team->{name} $team->{points}";
