package Kataron::Dev::Preview;
use v5.36;
use Config;
use Digest::SHA;
use File::Basename qw(dirname);
use File::Copy qw(copy);
use File::Path qw(make_path);
use File::Temp;
use JSON::PP qw(decode_json);
use Kataron::Dev::IO qw(checked capture write_file);

sub install_file ($src, $dst) {
    make_path(dirname($dst));
    copy($src, $dst) or die "$src -> $dst: $!";
}

# Build from a checkout. The editor's clean npm install is isolated from the
# developer's own node_modules and out directories.
sub editor ($output) {
    my $tmp = File::Temp->newdir;
    for my $file (split /\0/, capture(qw(git ls-files -z -- LICENSE editors/vscode))) {
        install_file($file, "$tmp/$file");
    }
    my $dir = "$tmp/editors/vscode";
    checked(qw(npm ci --no-fund --no-audit --prefix), $dir);
    checked(qw(npm --prefix), $dir, qw(run package -- --out), $output);
}

sub run ($options) {
    my $output = $options->{output} // die "Specify --output for the preview directory\n";
    die "Destination exists: $output\n" if -e $output || -l $output;
    my $stage = File::Temp->newdir(DIR => dirname($output));
    my $build = capture(qw(cargo build --locked --release --bin kataron --message-format=json-render-diagnostics));
    my ($exe) = map { $_->{executable} }
        grep { $_->{executable} && $_->{target}{name} eq 'kataron' }
        map { decode_json($_) } split /\n/, $build;
    die "Cargo did not report a Kataron executable\n" unless defined $exe;
    my $name = "kataron$Config{_exe}";
    my @files = ('LICENSE', split /\0/, capture(qw(git ls-files -z -- example/first)));
    for my $file (@files) {
        install_file($file, "$stage/$file");
    }
    install_file($exe, "$stage/$name");
    chmod 0755, "$stage/$name" or die $!;
    checked("$stage/$name", qw(check --strict --types --root), "$stage/example/first");
    push @files, $name;
    if ($options->{vscode}) {
        editor("$stage/kataron.vsix");
        push @files, 'kataron.vsix';
    }
    my $rev = capture(qw(git rev-parse HEAD));
    chomp $rev;
    $rev .= ' (local changes)' if length capture(qw(git status --porcelain --untracked-files=normal));
    write_file("$stage/BUILD.txt", "$rev\n$Config{archname}\n" . capture(qw(rustc -Vv)));
    push @files, 'BUILD.txt';
    my $sums = '';
    for my $file (sort @files) {
        my $digest = Digest::SHA->new(256)->addfile("$stage/$file", 'b')->hexdigest;
        $sums .= "$digest  $file\n";
    }
    write_file("$stage/SHA256SUMS", $sums);
    rename("$stage", $output) or die "Cannot publish $output: $!\n";
    say "Preview ready in $output";
}
1;
