use v5.40;
use Test::More;
BEGIN {
    for my $file (qw(Mouse.pm Moo.pm)) {
        next if eval { require $file; 1 };
        plan skip_all => "$file is optional"
            if !$ENV{KATARON_REQUIRE_FRAMEWORKS} && $@ =~ /^Can't locate \Q$file\E in/;
        die $@;
    }
}

{
    package RoleTest::Measure;
    use Mouse::Role;
    sub size { 42 }
    package RoleTest::Sized;
    use Mouse::Role;
    with 'RoleTest::Measure' => { -alias => { size => 'raw' }, -excludes => ['size'] };
    package RoleTest::Base;
    use Mouse;
    sub size { 'parent' }
    package RoleTest::Box;
    use Mouse;
    extends 'RoleTest::Base';
    with 'RoleTest::Sized' => { -alias => { raw => 'value' }, -excludes => 'raw' };
}
my $box = RoleTest::Box->new;
is $box->value, 42, 'two successive aliases preserve the implementation';
is $box->size, 'parent', 'excluded method does not hide the parent';
ok !$box->can('raw'), 'the intermediate name was removed';
ok !$box->isa('RoleTest::Measure'), 'roles are not ancestors';

{
    package RoleTest::Tiny;
    use Moo::Role;
    sub size { 42 }
    package RoleTest::Invalid;
    use Moo;
    ::ok !eval { with 'RoleTest::Tiny' => { -alias => {size => 'raw'} }; 1 },
        'Moo does not accept Mouse application options';
}

our @order;
for my $provider (qw(Mouse Moo)) {
    my $build = <<'PERL';
package DemoPROVIDER::Shift;
use PROVIDER;
has n => (is => 'ro', init_arg => undef);
sub BUILD { my $obj = shift; $obj->{n} = 42 }
package DemoPROVIDER::List;
use PROVIDER;
has n => (is => 'ro', init_arg => undef);
sub BUILD { my ($obj, $args) = @_; $obj->{n} = 42 }
[DemoPROVIDER::Shift->new->n, DemoPROVIDER::List->new->n]
PERL
    $build =~ s/PROVIDER/$provider/g;
    my $values = eval $build;
    is $@, '', "$provider runs BUILD for both argument forms";
    is_deeply $values, [42, 42], "$provider passes the instance first";

    @order = ();
    my $code = <<'PERL';
package DemoPROVIDER::Trace;
use PROVIDER::Role;
before go => sub { push @main::order, 'before' };
after go => sub { push @main::order, 'after' };
around go => sub { my $next = shift; push @main::order, 'around'; $next->(@_) + 1 };
package DemoPROVIDER::Parent;
use PROVIDER;
sub go { push @main::order, 'go'; 41 }
package DemoPROVIDER::Child;
use PROVIDER;
extends 'DemoPROVIDER::Parent';
with 'DemoPROVIDER::Trace';
DemoPROVIDER::Child->new->go
PERL
    $code =~ s/PROVIDER/$provider/g;
    my $got = eval $code;
    is $@, '', "$provider applies modifiers to inherited methods";
    is $got, 42, "$provider around replaces the result";
    is_deeply \@order, [qw(before around go after)], "$provider applies the enclosing modifiers in order";
}
done_testing;
