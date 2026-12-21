use v5.40;
use Test::More;
my @warnings;
BEGIN { $SIG{__WARN__} = sub { push @warnings, @_ } }
use Typist;
use Typist -runtime;
use Typist;
BEGIN { $SIG{__WARN__} = 'DEFAULT' }
is_deeply \@warnings, [], 'repeated imports do not redefine the helpers';
sub read_int :T(Int -> Int) ($n) { $n }
eval { read_int('oops') };
like $@, qr/argument 1 expected Int/, 'runtime option is retained';
eval q{ package Local::Existing; sub type { 42 } use Typist; };
like $@, qr/already defines type/, 'avoid overriding an existing helper name';
is Local::Existing::type(), 42, 'existing implementation is preserved';
done_testing;
