use v5.36;
use Test::More;
use Kataron::Dev::Architecture::Runtime;
use Kataron::Dev::Contract;
use Kataron::Dev::TestDeps;

my $path = 'perl/lib/Kataron/Boundary/Matcher.pm';
my $package = "package Kataron::Boundary::Matcher;\n";
for my $edge ('use Kataron::Runtime;', 'Kataron::Magic::_brand($v)',
              'require "Kataron/Runtime/Registry.pm";', "use parent 'Kataron::Compiler';",
              'require Kataron;', 'Kataron::Dev::IO::capture()', 'system @cmd') {
    ok Kataron::Dev::Architecture::Runtime::perl_edges($path, $package.$edge), "reject $edge";
}
ok !Kataron::Dev::Architecture::Runtime::perl_edges($path, $package.'use Kataron::Contract ();'), 'schema dependency';
ok Kataron::Dev::Architecture::Runtime::perl_edges('perl/lib/New.pm', ''), 'unowned package';
for my ($file, $edge) (
    'xs/keywords.h', '#include "magic/value.h"',
    'xs/magic/code.h', 'kt_scan(cursor);',
    'xs/magic/contracts.h', 'call_pv("Kataron::Compiler::compile_unit", G_SCALAR);',
    'xs/source.xsi', 'INCLUDE: magic.xsi',
    'xs/new.h', '',
) {
    ok Kataron::Dev::Architecture::Runtime::xs_edges("perl/$file", $edge), "reject $file $edge";
}
ok !Kataron::Dev::Architecture::Runtime::xs_edges('perl/xs/keywords.h', '#include "cursor.h"'), 'shared cursor';

my $spec = +{version=>1, atoms=>['Int'], field=>[qw(optional value)],
    policy=>+{slots=>['Int'], proof=>['Int'], brands=>['Int'], wrapper_ops=>+{goto_expression=>'OP_GOTO'}},
    nodes=>+{pair=>[qw(left right)]}, native=>+{}};
my $first = Kataron::Dev::Contract::bindings($spec);
$spec->{nodes}{pair} = [qw(right left)];
my $second = Kataron::Dev::Contract::bindings($spec);
for my $file (sort keys %$first) {
    isnt $first->{$file}, $second->{$file}, "$file detects field reordering";
}
for my $bad (['a','a'], ['a?', 'b'], ['a*', 'b'], ['bad-field']) {
    $spec->{nodes}{pair} = $bad;
    eval { Kataron::Dev::Contract::bindings($spec) };
    ok $@, "invalid layout @$bad";
}

$spec->{nodes}{pair} = [qw(left right)];
for my ($key, $bad) (slots=>['Unknown'], proof=>['Int','Int'], brands=>[], wrapper_ops=>+{jump=>'not_an_op'}) {
    local $spec->{policy}{$key} = $bad;
    eval { Kataron::Dev::Contract::bindings($spec) };
    ok $@, "reject invalid $key";
}
my $entry = ('a' x 64).'  M/MO/MOO/Dist-1.0.tar.gz';
is scalar Kataron::Dev::TestDeps::entries($entry), 1;
for my $bad ('', 'unverified', "$entry\n$entry", $entry =~ s@Dist@../Dist@r) {
    eval { Kataron::Dev::TestDeps::entries($bad) };
    ok $@, 'fail closed on malformed or duplicate lock entries';
}
for my ($owner, $dep) (qw(Provider/Objects Runtime Provider/TypeTiny Checked
                         Provider/TypeTiny Adapter::Mouse Provider/Moo Provider::Mouse
                         Provider/Attributes Runtime Adapter/Mouse Compiler
                         Adapter/TypeTiny Compiler Boundary Adapter::TypeTiny)) {
    my $name = $owner =~ s{/}{::}gr;
    ok Kataron::Dev::Architecture::Runtime::perl_edges("perl/lib/Kataron/$owner.pm",
        "package Kataron::$name; use Kataron::$dep ();"), "reject $name dependency on $dep";
}
done_testing;
