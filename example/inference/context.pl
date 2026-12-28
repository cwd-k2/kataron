use v5.40;

# Run check --types to compare scalar and list results.
my %scores = (red => 7, blue => 9);
my $total = keys %scores;
my @names = sort keys %scores;
say "$total @names";

my @row = ('old');
unshift @row, 1;
push @row, 3;
my $removed = splice(@row, 1, 1, 2);
my @ends = splice(@row, 1);
my $first = shift @row;
my $empty = pop @row;
say "$removed $first @ends";
say $empty // 'empty';
