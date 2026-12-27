use v5.40;
my $record = +{id => 1, tag => 'item'};
my $id = Local::lookup($record, 'id');
my $tag = Local::lookup($record, 'tag');
