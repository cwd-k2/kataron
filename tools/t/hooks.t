use v5.36;
use Test::More;
use Cwd qw(getcwd);
use File::Temp;
use Kataron::Dev::Hooks;
use Kataron::Dev::Layout;
use Kataron::Dev::IO qw(capture checked read_file write_file);

# Run against an independent repository even when called from a hook.
my $root = getcwd();
my $repo = File::Temp->newdir;
local %ENV = %ENV;
delete @ENV{grep { /^GIT_/ } keys %ENV};
chdir $repo or die $!;
checked(qw(git init -q));
Kataron::Dev::Hooks::run({});
is capture(qw(git config --local core.hooksPath)), "tools/hooks\n", 'enable locally';

mkdir 'src' or die $!;
write_file('src/input.rs', 'include_str!("missing.md");');
checked(qw(git add src/input.rs));
chomp(my $tree = capture(qw(git write-tree)));
write_file('src/input.rs', 'fn main() {}');
write_file('src/missing.md', 'unstaged');
eval {
    Kataron::Dev::Hooks::snapshot($tree, sub ($dir) {
        ok !-e 'src/missing.md', 'untracked file cannot mask a missing target';
        Kataron::Dev::Layout::run({});
    });
};
like $@, qr/invalid production input src\/missing.md/, 'check staged bytes';
is getcwd(), "$repo", 'restore directory on failure';
is read_file('src/input.rs'), 'fn main() {}', 'leave working tree alone';
is capture(qw(git write-tree)), "$tree\n", 'leave index alone';
checked(qw(git add src/input.rs));
my $good = capture(qw(git write-tree));
chomp $good;
write_file('src/input.rs', 'include_str!("broken.md");');
Kataron::Dev::Hooks::snapshot($good, sub ($dir) {
    Kataron::Dev::Layout::run({});
    is read_file('src/input.rs'), 'fn main() {}', 'ignore broken unstaged edit';
});
my $zero = '0' x length $tree;
my $lines = "a $tree b $zero\nc $tree d $zero\n(delete) $zero b $tree\ne $good f $tree\n";
open my $updates, '<', \$lines or die $!;
is_deeply [Kataron::Dev::Hooks::push_trees($updates)], [$tree,$good], 'skip deletion and repeated trees';
chdir $root or die $!;
done_testing;
