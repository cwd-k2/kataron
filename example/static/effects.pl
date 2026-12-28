package Example::EffectSets;
use v5.40;
use Kataron;
use Kataron::Meta::Effect qw(union_effects common_effects without_effects);

# Form a policy from effect sets. Subtraction alone handles no exceptions.
def Allowed = union_effects(IO, State);
def Local = common_effects<Allowed, IO>;
def remove($mask: Effect) = def ($row: Effect) { without_effects($row, $mask) };
def no_writes = remove(State);
def Apply($f: Effect -> Effect, $row: Effect): Effect { $f->($row) }
def Logging = Apply(no_writes, Allowed);
def fits: IsSubset<Logging, Local> = auto_prove();
def enough: IsSubset<IO, Logging> = auto_prove();

sub log_line[Logging]($text: Str): Void { say $text; return }
log_line('saved');
