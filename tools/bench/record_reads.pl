# Compare diagnostics, never treat an analyzer crash as a detection.
use v5.40;
use File::Temp qw(tempdir);
use FindBin;
use lib "$FindBin::Bin/../../perl/t/lib";
use KataronTest::Process ();

my ($psc, $before, $after) = @ARGV;
die "usage: $0 PSC KATARON-BEFORE KATARON-AFTER\n" unless @ARGV == 3;
my $dir = tempdir(CLEANUP => 1);
my $price = 'sub total { my $o = shift; $o->{cents} * ($o->{units} // 1) }';
my $pair = 'sub total { my ($r) = @_; $r->{cents} + 2 }';
my $alias = 'sub total { my $r = shift; my $s = $r; $s->{cents} * 2 }';
my $direct = 'sub total { $_[0]->{cents} + 2 }';
my $keyed = 'sub total { my ($r,$key)=@_; $r->{$key} * 2 }';
my $local = 'my $r = +{cents => 10}; my $s = $r;';
my $exists = 'sub total { my $r=shift; return 7 unless exists $r->{cents}; $r->{cents} * 2 }';
my $defined = 'sub total { my $r=shift; my $x=$r->{cents}; return 7 if !defined $x; $x * 2 }';
my $select = 'sub total { my $r=shift; defined $r->{cents} ? $r->{cents} * 2 : 7 }';
my $gated = 'sub total { my $r=shift; return 7 unless exists $r->{gate}; return 0 unless defined $r->{cents}; $r->{cents} * 2 }';
my @cases = (
    ['integer',          $price, 'total(+{cents=>10, units=>3})', 30],
    ['fraction',         $price, 'total(+{cents=>10, units=>1.5})', 15],
    ['omitted',          $price, 'total(+{cents=>10})', 10],
    ['defined-or',       $price, 'total(+{cents=>10, units=>undef})', 10],
    ['zero',             $price, 'total(+{cents=>10, units=>0})', 0],
    ['numeric text',     $price, 'total(+{cents=>"003", units=>2})', 6],
    ['extra key',        $price, 'total(+{cents=>10, tax=>2})', 10],
    ['shared',           "$price $local", 'total($s)', 10],
    ['rebound',          "$price $local".q{ $s = +{cents=>'bad'};}, 'total($r)', 10],
    ['stored digits',    "$price ".q{my $n='003';}, 'total(+{cents=>$n})', 3],
    ['read after copy',  q{sub total { my $r=shift; my $p=$r->{cents}; $p * 2 }}, 'total(+{cents=>4})', 8],
    ['fallback branch',  q{sub total { my $r=shift; return 0 unless defined $r->{cents}; $r->{cents} * 2 }}, 'total(+{other=>10})', 0],
    ['key selection',    $keyed, 'total(+{cents=>10, note=>"bad"}, "cents")', 20],
    ['missing',          $price, 'total(+{price=>10})', undef],
    ['invalid units',  $price, 'total(+{cents=>10, units=>"bad"})', undef],
    ['explicit undef',   $pair, 'total(+{cents=>undef})', undef],
    ['copy in callee',   $alias, 'total(+{cents=>"bad"})', undef],
    ['direct index',     $direct, 'total(+{cents=>"bad"})', undef],
    ['stored',           "$price ".q{my $r=+{cents=>'bad'};}, 'total($r)', undef],
    ['alias write',      "$price $local".q{ $s->{cents}='bad';}, 'total($r)', undef],
    ['key parameter',    $keyed, 'total(+{cents=>"bad"}, "cents")', undef],
    ['runtime key',      $keyed, 'total(+{cents=>"bad"}, lc "CENTS")', undef],
    ['branch',           q{sub total { my $r=shift; return 0 unless defined $r->{cents}; $r->{cents} * 2 }}, 'total(+{cents=>"bad"})', undef],
    ['scalar control',   q{my $text = 'bad';}, '$text + 1', undef],
    # Guard, mutation and lexical-key cases. Retain the original 24 above.
    ['exists omitted',   $exists, 'total(+{other=>10})', 7],
    ['defined undef',    $defined, 'total(+{cents=>undef})', 7],
    ['defined zero',     $defined, 'total(+{cents=>0})', 0],
    ['unreachable read', $gated, 'total(+{cents=>"bad"})', 7],
    ['delete alias',     "$exists $local".q{ delete $s->{cents};}, 'total($r)', 7],
    ['reinsert',         "$exists $local".q{ delete $s->{cents}; $r->{cents}=3;}, 'total($s)', 6],
    ['ternary absent',   $select, 'total(+{other=>1})', 7],
    ['lexical key',      "$keyed ".q{my $k='price';}, 'total(+{price=>1,label=>"bad"},$k)', 2],
    ['exists undef',     $exists, 'total(+{cents=>undef})', undef],
    ['defined text',     $defined, 'total(+{cents=>"bad"})', undef],
    ['reachable read',   $gated, 'total(+{gate=>undef,cents=>"bad"})', undef],
    ['alias undef',      "$exists $local".q{ $s->{cents}=undef;}, 'total($r)', undef],
    ['ternary text',     $select, 'total(+{cents=>"bad"})', undef],
    ['changed key',      "$keyed ".q{my $k='price'; $k='label';}, 'total(+{price=>1,label=>"bad"},$k)', undef],
);
# Exercise both paths of the same source. An undefined expectation
# means that this particular path must trigger a Perl warning.
my $branch = q{my $r=+{cents=>"bad"}; my $s=$r; if (@ARGV) { $s=+{cents=>5} }};
my $choice = q{my $r=+{cents=>3}; my $t=+{cents=>5}; my $s=@ARGV ? $r : $t;};
push @cases,
    ['possible repair', "$exists $branch".q{ $s->{cents}=4;}, 'total($r)', [8,undef]],
    ['possible removal', "$exists $branch".q{ delete $s->{cents};}, 'total($r)', [7,undef]],
    ['copy then repair', "$exists $branch".q{ my $p=$s; $p->{cents}=4;}, 'total($r)', [8,undef]],
    ['selected left', "$exists $choice".q{ $s->{cents}="bad";}, 'total($r)', [6,undef]],
    ['selected right', "$exists $choice".q{ $s->{cents}="bad";}, 'total($t)', [undef,10]],
    ['selected undef', "$exists $choice".q{ $s->{cents}=undef;}, 'total($r)', [6,undef]],
    ['writer', "$exists $branch".q{ $s->{cents}=4;}, 'total($s)', [8,8]],
    ['copy of writer', "$exists $branch".q{ my $p=$s; $p->{cents}=4;}, 'total($s)', [8,8]],
    ['writer removed', "$exists $branch".q{ delete $s->{cents};}, 'total($s)', [7,7]],
    ['different target', "$exists $choice".q{ $s=+{cents=>"bad"}; $s->{cents}="wrong";}, 'total($r)', [6,6]],
    ['selected delete', "$exists $choice".q{ delete $s->{cents};}, 'total($r)', [6,7]],
    ['defined after selection', "$defined $choice".q{ $s->{cents}=undef;}, 'total($r)', [6,7]];
my @tools = ([$psc,'check'], [$psc,'check','--strict','--warn-lossy-coercion',
    '--warn-possible-mismatch','--warn-possible-undef'], [$before,'check','--strict'], [$after,'check','--strict']);
say join "\t", qw(case perl PSC PSC+ before after);
my $id = 0;
for my $case (@cases) {
    my ($name, $setup, $expr, $expected) = @$case;
    my $file = "$dir/input" . ++$id . ".pl";
    open my $fh, '>', $file or die $!;
    say $fh "use strict;\nuse warnings;\n$setup\nmy \$value = $expr;\nprint \$value;";
    close $fh or die $!;
    my @paths = ref($expected) ? @$expected : ($expected);
    for my $i (0 .. $#paths) {
        my $want = $paths[$i];
        my ($status,$out,$err) = @{KataronTest::Process::run('', $^X, $file, ($i ? ('other') : ()))};
        die "$name path $i: $status $out $err" if $status || (defined $want
            ? $out ne "$want" || length $err : $err !~ /isn't numeric|uninitialized value/);
    }
    my @result;
    for my $tool (@tools) {
        my ($rc,$stdout,$stderr) = @{KataronTest::Process::run('', @$tool, $file)};
        my $text = "$stdout$stderr";
        my @codes = $text =~ /\Q$file\E:\d+:\d+[^\n]*?\[([\w-]+)\]/g;
        die "$name: @$tool ($rc) $text" if $rc != (@codes ? 256 : 0);
        push @result, @codes ? join(',', @codes) : '-';
    }
    say join "\t", $name, join('/', map { $_ // 'warning' } @paths), @result;
}
