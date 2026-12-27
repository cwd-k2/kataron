package Depot::Report::Table;
use v5.40;
use Kataron;
use Depot::Index;

# Rendering never depends on Perl's hash iteration order. A row callback
# can skip non-actionable records by returning an empty string.
sub render<T: Type>($title: Str, $entries: HashRef<T>, $row: [Pure](Str, T) -> Str): Str {
    my $out = length($title) ? "$title\n" : '';
    for my $id (sort keys %$entries) {
        my $value = Depot::Index::fetch($entries, $id);
        my $text = $row->($id, $value);
        $out .= "$text\n" if length($text);
    }
    return $out;
}

1;
