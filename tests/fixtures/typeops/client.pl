use v5.40;
my $record = +{id => 1, tag => 'item'};
my $id = Local::lookup($record, 'id');
my $tag = Local::lookup($record, 'tag');
my $items: TupleRef<Int, Str> = [1, 'item'];
my $first = Local::at($items, 0);
my $last = Local::at($items, -1);
my $missing = Local::at($items, 2);
