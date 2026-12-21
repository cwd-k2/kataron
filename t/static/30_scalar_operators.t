use v5.40;
use Test::More;
use FindBin;
use JSON::PP qw(decode_json);
use PPI;
use Typist::Static::Infer;
use Typist::Static::Analyzer;
use Typist::Type::Atom;

# The same source expressions can be consumed by another frontend.
open my $fh, '<:raw', "$FindBin::Bin/../fixtures/scalar-operators.json" or die $!;
my $fixture = decode_json(do { local $/; <$fh> });
close $fh;

my $env = { variables => {
    map { $_ => Typist::Type::Atom->new($fixture->{variables}{$_}) }
        keys $fixture->{variables}->%*
} };
for my $case ($fixture->{cases}->@*) {
    my $source = "$case->{expr};";
    my $doc = PPI::Document->new(\$source) or die $source;
    my $stmt = $doc->find_first('PPI::Statement');
    my $type = Typist::Static::Infer->infer_expr($stmt, $env);
    is $type && $type->to_string, $case->{type}, $case->{expr};
    my $rhs = Typist::Static::Infer->infer_expr_with_siblings($stmt->schild(0), $env);
    is $rhs && $rhs->to_string, $case->{type}, "RHS of $case->{expr}";
}

subtest 'check the result, not the first operand' => sub {
    my $source = <<'PERL';
use v5.40;
sub implicit :sig(() -> Int) () { 3 / 2 }
sub explicit :sig(() -> Int) () { return 3 / 2 }
sub bad_order :sig(() -> Bool) () { return 1 <=> 2 }
sub valid :sig(() -> Num) () { return 3 / 2 }
sub init :sig(() -> Int) () { my $v :sig(Int) = 3 / 2; $v }
sub mixed :sig(() -> Int) () { return 1 + 3 / 2 }
PERL
    my $diags = Typist::Static::Analyzer->analyze($source)->{diagnostics};
    is_deeply [sort map { $_->{line} } grep { $_->{kind} eq 'TypeMismatch' } @$diags],
        [2, 3, 4, 6, 7], 'explicit and implicit returns agree with initializers';
};

subtest 'method type arguments start after the invocant' => sub {
    my $source = <<'PERL';
package Example;
use v5.40;
sub first :sig((Str, Int) -> Str) ($self, $text, $i) { return $text }
sub last_arg :sig((Str, Int) -> Int) ($class, $text, $i) { return $i }
sub wrong :sig((Str, Int) -> Str) ($self, $text, $i) { return $i }
PERL
    my $diags = Typist::Static::Analyzer->analyze($source)->{diagnostics};
    is_deeply [map { $_->{line} } grep { $_->{kind} eq 'TypeMismatch' } @$diags],
        [5], 'both instance and class methods bind the final argument';
};

done_testing;
