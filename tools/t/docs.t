use v5.36;
use Test::More;
use File::Find qw(find);
use FindBin qw($RealBin);
use Kataron::Dev::IO qw(read_file);

# The first column is a list of module paths under the section's base.
# MkDocs can check page links but cannot validate these paths in prose.
chdir "$RealBin/../.." or die $!;
my ($root, @missing);
my $count = 0;
for (split /\n/, read_file('docs/development/modules.md')) {
    if (/^## .* in `([^`]+)`$/) {
        $root = $1;
        next;
    }
    next unless /^\| (`[^|]+) \|/;
    my $paths = $1;
    for my $path ($paths =~ /`([^`]+)`/g) {
        ++$count;
        push @missing, "$root/$path" unless defined $root && -e "$root/$path";
    }
}
ok $count, 'found module paths';
is_deeply \@missing, [], 'module index points to the current tree';
# The site does not contain the repository tree. Check main-branch
# targets locally so a moved example cannot silently break a public link.
my @broken;
find(+{no_chdir => 1, wanted => sub {
    return unless /\.md$/;
    my $doc = read_file($_);
    while ($doc =~ m{https://github\.com/cwd-k2/kataron/(?:blob|tree)/main/([^)\s#]+)}g) {
        push @broken, "$_ -> $1" unless -e $1;
    }
}}, 'docs', 'README.md');
is_deeply \@broken, [], 'repository links resolve in this checkout';
# The integration suite map lives outside MkDocs.
my $guide = read_file('tests/README.md');
my @links = $guide =~ m{\]\(([^)]+)\)}g;
ok @links, 'suite guide has local links';
is_deeply [grep { !-e "tests/$_" } @links], [], 'suite guide links resolve';
my @listed;
for my $line (split /\n/, $guide) {
    next unless $line =~ m{^\|[^|]+\| \[\w+\]\((\w+)/\) \| (.+) \|$};
    my ($area, $names) = ($1, $2);
    push @listed, map { "$area/$_" } $names =~ /`(\w+)`/g;
}
my @suites = grep { !m{^tests/common/} } glob('tests/*/*.rs tests/*/*/main.rs');
s{^tests/(\w+/\w+)(?:/main)?\.rs$}{$1} for @suites;
is_deeply [sort @listed], [sort @suites], 'suite guide lists each target in its area';
done_testing;
