package Kataron::Dev::Interpreter;
use v5.36;
use Cwd qw(abs_path);
use File::Temp;
use Kataron::Dev::Archive;
use Kataron::Dev::IO qw(write_file);
sub run ($options) {
    my $prefix = abs_path('.') . '/local/perl';
    my $version = '5.45.6';
    my $perl = "$prefix/bin/perl";
    unless (-x $perl) {
        my $dir = File::Temp->newdir;
        my $root = abs_path('.');
        chdir $dir or die $!;
        my $url = "https://www.cpan.org/src/5.0/perl-$version.tar.gz";
        my $pin = 'b26065040d58bc4edd724b77b779bb85eb7cbaca2b2ac0ec8ebbad6c41dd3141';
        write_file('perl.tar.gz', Kataron::Dev::Archive::bytes($url, $pin, $options->{archives}));
        system(qw(tar xzf perl.tar.gz)) == 0 or die "Extraction failed\n";
        chdir "perl-$version" or die $!;
        system(qw(sh Configure -des -Dusedevel -Dusevaluemagic -Duseithreads -Uversiononly),
               "-Dprefix=$prefix", qw(-Doptimize=-O2 -Dman1dir=none -Dman3dir=none)) == 0 or die "Configure failed\n";
        system('make', '-j'.($ENV{JOBS} // 4)) == 0 or die "Build failed\n";
        system('make', 'install') == 0 or die "Install failed\n";
        chdir $root or die $!;
    }
    system($perl, '-MConfig', '-e', 'die unless $^V == v'.$version.' && $Config{usevaluemagic} && $Config{taint_support}') == 0
        or die "Unsupported local interpreter\n";
}
1;
