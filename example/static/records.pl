package Example::Records;
use v5.40;
use Kataron;
use Kataron::Meta::Row qw(field);
use Kataron::Meta::Type qw(Optional defined_type nullable join_types);

# Choose the field type only once the caller supplies T.
def display_type($t: Type): Type {
    if (intrinsic::same_type($t, Int)) { Str } else { Bool }
}
def Entry<T: Type> = +{ id: T, label: display_type(T), note?: Str };
def Row = Entry<Int>;
def Id = field(Row, 'id');
def Label = field<Row, 'label'>;
def Note = field(Row, 'note');
def Text = defined_type(Note);
def Key = join_types(Id, Text);

my $row: Row = +{ id => 7, label => 'seven' };
my $key: Key = $row->{id};
my $label: Label = $row->{label};
my $note: Optional(Text) = $row->{note};
my $fallback: nullable(Str) = $note;
say "$key $label";
say $fallback // 'none';
