package Local::Rules;
use v5.40;
use Kataron::Rules::Types qw(operator Type Key result_for type_at literal_at);

sub lookup ($row, $key) {
    return $row->field($key)->nullable;
}

operator \&lookup, Type, Key;
result_for 'Local::lookup', \&lookup, type_at(0), literal_at(1);
1;
