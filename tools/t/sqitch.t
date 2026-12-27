use v5.36;
use Test::More;
use Kataron::Dev::Sqitch;
use Kataron::Dev::Sqitch::Adoption;
use Cwd qw(getcwd abs_path);
use File::Temp;
use File::Path qw(make_path);

my %ok = (files => 54, errors => 0, unchecked => 0, types => [+{type=>'Int'}]);
ok Kataron::Dev::Sqitch::complete(\%ok), 'complete report';
for my ($key, $value) (files => 53, errors => 1, unchecked => 1, inferenceComplete => 0,
        types => [], types => [+{}], types => [+{type=>'ArrayRef[Any]'}], types => [+{type=>'Unchecked'}]) {
    ok !Kataron::Dev::Sqitch::complete(+{%ok, $key => $value}), "reject incomplete $key";
}
{
    my $root = getcwd();
    my $tmp = File::Temp->newdir;
    chdir $tmp or die $!;
    make_path('lib/App/Sqitch');
    my $path = abs_path('lib/App/Sqitch/Plan.pm');
    my $before = +{ diagnostics => [map {
        +{ file=>$path, line=>$_, message=>"unresolved $_", code=>'Unchecked' }
    } 85,87,89] };
    my $after = +{ diagnostics => [map { +{%$_,severity=>'error'} } $before->{diagnostics}->@*] };
    $after->{diagnostics}[2]{line}=96;
    my $review = sub { eval { Kataron::Dev::Sqitch::Adoption::review_guard($before,$after); 1 } };
    ok $review->(), 'allow only the reviewed locations';
    {
        local $after->{diagnostics}[2]{line}=97;
        ok !$review->(), 'different position needs review';
    }
    {
        local $after->{diagnostics}[1]{message}='another call';
        ok !$review->(), 'same count cannot hide a changed issue';
    }
    push $after->{diagnostics}->@*, +{severity=>'hint'};
    ok !$review->(), 'the reference must not acquire an extra finding';
    chdir $root or die $!;
}
done_testing;
