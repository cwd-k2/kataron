package Kataron::Compiler;
use v5.40;

my (%files, %dependencies, %runtime);
sub runtime ($file) { $runtime{$file} = 1 if ${^GLOBAL_PHASE} eq 'START' }
sub include_source ($file) { $dependencies{$file} = 1 }

my $installed;

sub enable ($file) {
    die "Kataron: -check requires the initial compilation\n" unless ${^GLOBAL_PHASE} eq 'START';
    $files{$file} = 1;
    if (!$installed++) {
        eval q{ CHECK { Kataron::Compiler::_check() } 1 } or die $@;
    }
}

sub _input ($data) {
    require File::Temp;
    my $file = File::Temp->new(UNLINK => 1);
    binmode $file;
    print {$file} $data or die "Kataron: writing checker input: $!";
    close $file or die "Kataron: closing checker input: $!";
    return $file;
}

sub _check () {
    Kataron::Rules::_freeze() if defined &Kataron::Rules::_freeze;
    my @paths = sort keys %{ { %files, %dependencies } };
    die "Kataron: -check needs saved files\n" if grep { !-f $_ } @paths;
    my $exe = $ENV{KATARON_CHECK_BIN} // 'kataron-check';
    my (@args, $rules, $ops);
    if (defined &Kataron::Optree::export_json && defined(my $json = Kataron::Optree::export_json(\%files))) {
        $ops = _input($json);
        push @args, '--perl-ops', $ops->filename;
    }
    if (defined &Kataron::Rules::_registered && Kataron::Rules::_registered()) {
        # Never replace a project's on-disk rules with the subset of modules
        # loaded in one compilation. The checker merges both sets for this run.
        $rules = _input(Kataron::Rules::rules_json());
        push @args, '--rules', $rules->filename;
    }
    if (grep { $runtime{$_} } @paths) {
        open my $pipe, '-|', $exe, '--runtime-proofs', @args, '--', @paths
            or die "Kataron: cannot run $exe: $!\n";
        my $json = do { local $/; <$pipe> };
        close $pipe or die "Kataron: static check failed\n";
        require Kataron::RuntimeProof;
        Kataron::RuntimeProof::install($json, \%runtime);
        return;
    }
    system { $exe } $exe, @args, '--', @paths;
    die "Kataron: cannot run $exe: $!\n" if $? == -1;
    die "Kataron: static check failed\n" if $?;
}

1;
