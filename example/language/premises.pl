package Example::Premises;
use v5.40;
use Kataron;

def Encodable: Type -> Prop = axiom();
impl Encodable<Int> = axiom();

# Share one premise across two container rules.
where<T: Type> (Encodable<T>) {
    impl Encodable<ArrayRef<T>> = axiom();
    impl Encodable<HashRef<T>> = axiom();
}
def proof: Encodable<HashRef<ArrayRef<Int>>> = auto_prove();

sub encode_batch<T: Type>($data: T): T where Encodable<T> { $data }
my $rows: HashRef<ArrayRef<Int>> = +{ codes => [42] };
my $batch = encode_batch($rows);
say $batch->{codes}[0];
