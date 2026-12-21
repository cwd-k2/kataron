package Typist;
use v5.40;
our $VERSION = '0.200';
my (%files, %dependencies);
sub _dependency ($file) { $dependencies{$file} = 1 }

my $installed;
my %packages;

sub import ($class, @opts) {
    my ($pkg, $file) = caller;
    my %opts = map { $_ => 1 } @opts;
    die "Typist: unknown option $_\n" for grep { $_ ne '-check' && $_ ne '-runtime' } @opts;
    if ($opts{'-check'}) {
        die "Typist: -check requires the initial compilation\n" unless ${^GLOBAL_PHASE} eq 'START';
        $files{$file} = 1;
        if (!$installed++) {
            eval q{ CHECK { Typist::_check() } 1 } or die $@;
        }
    }
    require Typist::Runtime if $opts{'-runtime'};
    # Command-line -MTypist=-check and a file's own use Typist can target
    # the same package. Keep one set of hooks and add options monotonically.
    if (my $active = $packages{$pkg}) {
        $active->{$_} = 1 for keys %opts;
        return;
    }
    no strict 'refs';
    for my $helper (qw(type refine assert_subtype declare data match newtype)) {
        die "Typist: $pkg already defines $helper\n" if defined &{"$pkg\::$helper"};
    }
    $packages{$pkg} = \%opts;
    require Typist::Registry;
    my $types = Typist::Registry::types($pkg);
    for my $kind (qw(CODE SCALAR)) {
        my $hook = $pkg . '::MODIFY_' . $kind . '_ATTRIBUTES';
        my $previous = *{$hook}{CODE};
        no warnings 'redefine';
        *{$hook} = sub ($target, $ref, @attrs) {
            die "Typist: duplicate :T attribute\n" if (grep { /\AT\(/ } @attrs) > 1;
            my @rest;
            for my $a (@attrs) {
                if ($a =~ /\AT\((.+)\)\z/s) {
                    Typist::Runtime::attach($types,$target,$ref,$kind,$1) if $opts{'-runtime'};
                } else { push @rest, $a }
            }
            return $previous && @rest ? $previous->($target,$ref,@rest) : @rest;
        };
    }
    *{"$pkg\::type"} = sub ($name, $expr) {
        Typist::Registry::alias($pkg, $name, $expr);
    };
    *{"$pkg\::refine"} = sub ($name, $expr, $predicate) {
        Typist::Registry::refine($pkg, $name, $expr, $predicate);
    };
    *{"$pkg\::assert_subtype"} = sub ($from, $to) {
        die "Typist: assert_subtype requires use Typist -check and BEGIN\n"
            unless $opts{'-check'} && ${^GLOBAL_PHASE} eq 'START';
    };
    *{"$pkg\::declare"} = sub ($name, $expr) { };
    *{"$pkg\::data"} = sub ($name,@pairs) {
        require Typist::Data;
        Typist::Data::install($pkg,$types,$name,@pairs);
    };
    *{"$pkg\::match"} = sub ($value,@arms) {
        require Typist::Data;
        Typist::Data::dispatch($value,@arms);
    };
    *{"$pkg\::newtype"} = sub ($name, $expr) {
        die "Typist: invalid constructor $name\n" unless $name =~ /\A[A-Z]\w*\z/;
        require Typist::Runtime;
        my $base = Typist::Runtime::type($types,$expr);
        my $class = "$pkg\::$name";
        die "Typist: duplicate extractor $class\::unwrap\n" if defined &{"$class\::unwrap"};
        Typist::Registry::register_type($pkg, $name, ['named',$class], sub ($value) {
            Typist::Runtime::check($base,$value,{},$class);
            bless \$value,$class;
        });
        *{"$class\::unwrap"} = sub ($value) {
            Typist::Runtime::check(['named',$class],$value,{},"$class\::unwrap");
            $$value;
        };
    };
}

sub _check () {
    Typist::Rules::_freeze() if defined &Typist::Rules::_freeze;
    my @paths = sort keys %{ { %files, %dependencies } };
    die "Typist: -check needs saved files\n" if grep { !-f $_ } @paths;
    my $exe = $ENV{TYPIST_CHECK_BIN} // 'typist-check';
    my (@args, $rules);
    if (defined &Typist::Rules::_registered && Typist::Rules::_registered()) {
        # Never replace a project's on-disk rules with the subset of modules
        # loaded in one compilation. The checker merges both sets for this run.
        require File::Temp;
        $rules = File::Temp->new(UNLINK => 1);
        binmode $rules;
        print {$rules} Typist::Rules::rules_json() or die "Typist: writing rules: $!";
        close $rules or die "Typist: closing rules: $!";
        push @args, '--rules', $rules->filename;
    }
    system { $exe } $exe, @args, '--', @paths;
    die "Typist: cannot run $exe: $!\n" if $? == -1;
    die "Typist: static check failed\n" if $?;
}

1;
