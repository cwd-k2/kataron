use v5.36;
use Test::More;
use Kataron::Dev::Sqitch;

my %ok = (files => 54, errors => 0, unchecked => 0, types => [{type=>'Int'}]);
ok Kataron::Dev::Sqitch::complete(\%ok), 'complete report';
for my ($key, $value) (files => 53, errors => 1, unchecked => 1, inferenceComplete => 0,
        types => [], types => [{}], types => [{type=>'ArrayRef[Any]'}], types => [{type=>'Unchecked'}]) {
    ok !Kataron::Dev::Sqitch::complete({%ok, $key => $value}), "reject incomplete $key";
}
done_testing;
