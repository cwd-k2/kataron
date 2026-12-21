package Local::Rules;
use v5.40;
use Typist::Rules qw(type_rule call_rule);

# A project can generate signatures from a schema during compilation.
BEGIN {
    type_rule 'Local::Settings', Count => 'Int';
    my %schema = (port => 'Count', host => 'Str');
    for my $key (sort keys %schema) {
        call_rule 'Local::Settings', 'setting', "Str -> $schema{$key} ![]",
            when => [0, $key];
    }
    call_rule 'Local::Settings', 'first', '<T> ArrayRef[T] -> T? ![]';
}
1;
