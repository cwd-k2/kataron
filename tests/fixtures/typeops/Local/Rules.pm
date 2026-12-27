package Local::Rules;
use v5.40;
use Local::Types ();
use Kataron::Rules::For 'Local';

result 'lookup', [Type, Key], sub ($row, $key) {
    return $row->field($key)->nullable;
};
result 'at', \&Local::Types::maybe_item;
1;
