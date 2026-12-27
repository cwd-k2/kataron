package Kataron::Dev::TestDeps;
use v5.36;
use Cwd qw(getcwd);
use Digest::SHA qw(sha256_hex);
use File::Basename qw(basename);
use File::Path qw(make_path);
use File::Temp;
use Kataron::Dev::Archive;
use Kataron::Dev::IO qw(capture checked read_file write_file);
use Kataron::Dev::Interpreter;

sub entries ($text) {
    my (@items, %seen);
    for (split /\n/, $text) {
        my ($pin, $path) = /\A([a-f0-9]{64})  ([A-Z]\/[A-Z]{2}\/[A-Z0-9]+\/[\w.-]+\.tar\.gz)\z/
            or die "Invalid Perl dependency lock entry: $_\n";
        die "Duplicate archive $path\n" if $seen{basename $path}++;
        push @items, [$pin, $path];
    }
    die "Empty Perl dependency lock\n" unless @items;
    return @items;
}

sub build ($perl, $base, $archive, $data) {
    my $dir = File::Temp->newdir;
    my $root = getcwd();
    write_file("$dir/source.tar.gz", $data);
    checked(qw(tar xzf), "$dir/source.tar.gz", '-C', "$dir");
    my $dist = basename($archive, '.tar.gz');
    chdir "$dir/$dist" or die "$dist: $!";
    # Use the distribution's own installer, with no resolver or network
    # access required beyond the ordered, verified archive set.
    my $ok = eval {
        if (-f 'Build.PL') {
            checked($perl, 'Build.PL', '--install_base', $base);
            checked($perl, 'Build');
            checked($perl, 'Build', 'install', '--install_base', $base);
        } else {
            checked($perl, 'Makefile.PL', "INSTALL_BASE=$base");
            checked('make');
            checked('make', 'install');
        }
        1;
    };
    my $error = $@;
    chdir $root or die $!;
    die $error unless $ok;
}

sub verify ($perl, $lib) {
    local $ENV{PERL5LIB} = $lib;
    checked($perl, '-e', q{
        require Moo;
        require Mouse;
        die "Mouse XS unavailable\n" unless Mouse::Util::MOUSE_XS();
        for my $name (@ARGV) {
            require $name;
            die "Dependency outside locked prefix: $name\n"
                unless index($INC{$name} // '', "$ENV{PERL5LIB}/") == 0;
        }
    }, qw(Moo.pm Mouse.pm Data/Validator.pm Function/Return.pm Types/Common/Numeric.pm
        Exporter/Tiny.pm Type/Tiny.pm Types/Standard.pm Type/Params.pm Sub/Quote.pm Class/Method/Modifiers.pm Role/Tiny.pm Module/Build.pm ExtUtils/Config.pm ExtUtils/InstallPaths.pm ExtUtils/Helpers.pm Module/Build/Tiny.pm Devel/CheckCompiler.pm Module/Build/XSUtil.pm));
}

sub prepare ($root, $archives = undef) {
    my $perl = "$root/local/perl/bin/perl";
    die "Run perl tools/bin/kataron-dev test-deps first\n" unless -x $perl;
    my $lock = read_file('tools/deps/perl.lock');
    my @items = entries($lock);
    local %ENV = %ENV;
    delete @ENV{qw(PERL5OPT PERL5LIB PERL_LOCAL_LIB_ROOT PERL_MM_OPT PERL_MB_OPT PERL_USE_UNSAFE_INC MOUSE_PUREPERL)};
    my $abi = capture($perl, '-MConfig', '-e', 'print "$^V $Config{archname} $Config{usevaluemagic}"');
    my $parent = "$root/local/test-deps";
    my $prefix = "$parent/" . sha256_hex("$abi\n$lock");
    my $lib = "$prefix/lib/perl5";
    unless (-d $prefix) {
        make_path($parent);
        my $stage = File::Temp->newdir(DIR => $parent);
        local $ENV{PERL5LIB} = "$stage/lib/perl5";
        for my $item (@items) {
            my ($pin, $archive) = @$item;
            my $url = "https://cpan.metacpan.org/authors/id/$archive";
            build($perl, "$stage", $archive, Kataron::Dev::Archive::bytes($url, $pin, $archives));
        }
        verify($perl, "$stage/lib/perl5");
        rename "$stage", $prefix or -d $prefix or die "Publishing test dependencies: $!";
    }
    verify($perl, $lib);
    return $lib;
}

sub run ($options) {
    Kataron::Dev::Interpreter::run($options);
    say prepare(getcwd(), $options->{archives});
}
1;
