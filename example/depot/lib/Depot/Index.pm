package Depot::Index;
use v5.40;
use Kataron;

sub fetch<T: Type>($table: HashRef<T>, $key: Str): T {
    return $table->{$key} // die "missing: $key\n";
}

sub insert<T: Type>($table: HashRef<T>, $key: Str, $value: T): Str {
    die "already exists: $key\n" if exists $table->{$key};
    $table->{$key} = $value;
    return $key;
}

sub sum<T: Type, E: Effect>[E]($table: HashRef<T>, $value: [E](T) -> Int): Int {
    my $total = 0;
    for my $row (values %$table) {
        $total += $value->($row);
    }
    return $total;
}

1;
