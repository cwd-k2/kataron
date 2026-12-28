use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron ':runtime';

class Demo::Counter {
    field $count: Int :param :reader;
    method advance(): Int {
        $count = $count + 1;
        return $count;
    }
}

package Example::Fields;
my $counter = Demo::Counter->new(count => 41);
say $counter->advance;
