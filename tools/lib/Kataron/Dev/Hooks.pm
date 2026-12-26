package Kataron::Dev::Hooks;
use v5.36;
use Cwd qw(getcwd);
use File::Temp;
use Kataron::Dev::IO qw(capture checked);

sub run ($options) {
    checked(qw(git config --local core.hooksPath tools/hooks));
}

# Materialize an immutable tree with its own index. Neither unstaged edits
# nor the branch currently checked out may influence the result.
sub snapshot ($tree, $verify) {
    my $root = getcwd();
    my $dir = File::Temp->newdir;
    local %ENV = %ENV;
    chomp(my $git = capture(qw(git rev-parse --absolute-git-dir)));
    @ENV{qw(GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE)} = ($git, "$dir", "$dir/index");
    checked(qw(git read-tree), $tree);
    checked(qw(git checkout-index -a), "--prefix=$dir/");
    chdir $dir or die $!;
    my $ok = eval { $verify->($root); 1 };
    my $error = $@;
    chdir $root or die $!;
    die $error unless $ok;
}

sub layout () {
    checked($^X, 'tools/bin/kataron-dev', 'layout');
    checked($^X, 'tools/bin/kataron-dev', 'architecture');
    checked(qw(prove -Itools/lib tools/t));
}

sub pre_commit () {
    chomp(my $tree = capture(qw(git write-tree)));
    snapshot($tree, sub ($root) { layout() });
}

sub push_trees ($input) {
    my %seen;
    my @trees;
    while (my $line = <$input>) {
        my ($ref, $oid) = split ' ', $line;
        next if $oid =~ /\A0+\z/;
        die "Invalid object for $ref\n" unless $oid =~ /\A[0-9a-f]+\z/;
        chomp(my $tree = capture(qw(git rev-parse --verify), "$oid^{tree}"));
        push @trees, $tree unless $seen{$tree}++;
    }
    return @trees;
}

sub pre_push () {
    for my $tree (push_trees(\*STDIN)) {
        snapshot($tree, sub ($root) {
            layout();
            local @INC = (getcwd() . '/tools/lib', @INC);
            require Kataron::Dev::RuntimeTests;
            Kataron::Dev::RuntimeTests::verify($root);
        });
    }
}
1;
