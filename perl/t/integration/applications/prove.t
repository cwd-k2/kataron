use v5.40;
use Test::More;
use File::Temp qw(tempdir);
use lib '../example/prove/lib';
BEGIN {
    eval { require App::Prove; 1 } or plan skip_all => 'App::Prove not installed';
}
use App::Prove::Plugin::KataronShard;

my $dir = tempdir(CLEANUP => 1);
my @paths = map { "$dir/$_.t" } 1..5;
for my $path (@paths) {
    open my $fh, '>', $path or die $!;
    print {$fh} "print qq{1..1\nok 1\n};\n";
    close $fh or die $!;
}

my $app = App::Prove->new;
sub select_tests(@args) {
    @{$app->argv} = @paths;
    App::Prove::Plugin::KataronShard->load(+{app_prove => $app, args => \@args});
    return $app->argv;
}
is_deeply(select_tests('1','2'), [@paths[0,2,4]], 'odd positions');
is_deeply(select_tests('2','2'), [@paths[1,3]], 'even positions');
for my $bad (['0','2'], ['3','2'], ['a','2'], ['1','6'], ['1']) {
    eval { select_tests(@$bad) };
    ok($@, "rejected @$bad");
    is_deeply($app->argv, \@paths, 'no partial modification');
}
unlink $paths[-1] or die $!;
eval { select_tests('1','2') };
like($@, qr/expected an explicit test file/, 'validate the manifest before a write');
is_deeply($app->argv, \@paths, 'original tests retained');
done_testing;
