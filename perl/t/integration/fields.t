use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;
plan skip_all => 'requires checker' unless -x $checker;

my $src = <<'SOURCE';
use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron ':runtime';
class Counter {
    def __PACKAGE__: Type { value: Int }
    field $value :param :reader;
    method put($next) { $value = $next }
    method shadow() { my $value = 'local'; $value = 'changed'; $value }
}
SOURCE
like run($src . q{ Counter->new(value => 'bad'); })->[2],
    qr/field .*expected Int/, 'check private constructor storage';
runs($src . q{
    my $c = Counter->new(value => 7);
    eval { $c->put('bad') };
    die 'missed store' unless $@ =~ /expected Int/;
    say $c->value;
    say $c->shadow;
}, "7\nchanged\n", 'reject before store and keep shadow variables separate');
runs(<<'SOURCE', "42\n", 'check after user adjustment');
use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron ':runtime';
class Adjusted {
    field $value: Int :reader;
    ADJUST { $value = 42 }
}
say Adjusted->new->value;
SOURCE
runs(<<'SOURCE', "1\n2\n", 'normal branch exits agree with final storage checks');
use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron ':runtime';
class Branch {
    field $which: Int :param;
    field $n: Int :reader;
    ADJUST {
        if ($which == 1) { $n = 1 }
        elsif ($which == 2) { $n = 2 }
        else { die 'bad selector' }
    }
}
say Branch->new(which => 1)->n;
say Branch->new(which => 2)->n;
SOURCE
runs(<<'SOURCE', "1\n2\n3\n", 'loop exits agree with final storage checks');
use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron ':runtime';
class Loops {
    field $post: Int :reader;
    field $continued: Int :reader;
    field $escaped: Int :reader;
    ADJUST {
        do { $post = 1 } while 0;
        for (1) { next } continue { $continued = 2 }
        OUT: while (1) { while (1) { $escaped = 3; last OUT } }
    }
}
my $obj = Loops->new;
say $obj->post;
say $obj->continued;
say $obj->escaped;
SOURCE
done_testing;
