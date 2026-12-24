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

sub _check () {
    Kataron::Rules::_freeze() if defined &Kataron::Rules::_freeze;
    my @paths = sort keys %{ { %files, %dependencies } };
    die "Kataron: -check needs saved files\n" if grep { !-f $_ } @paths;
    my $exe = $ENV{KATARON_CHECK_BIN} // 'kataron-check';
    my (@args, $rules);
    if (defined &Kataron::Rules::_registered && Kataron::Rules::_registered()) {
        # Never replace a project's on-disk rules with the subset of modules
        # loaded in one compilation. The checker merges both sets for this run.
        require File::Temp;
        $rules = File::Temp->new(UNLINK => 1);
        binmode $rules;
        print {$rules} Kataron::Rules::rules_json() or die "Kataron: writing rules: $!";
        close $rules or die "Kataron: closing rules: $!";
        push @args, '--rules', $rules->filename;
    }
    if (grep { $runtime{$_} } @paths) {
        open my $pipe, '-|', $exe, '--runtime-proofs', @args, '--', @paths
            or die "Kataron: cannot run $exe: $!\n";
        my $json = do { local $/; <$pipe> };
        close $pipe or die "Kataron: static check failed\n";
        _install($json);
        return;
    }
    system { $exe } $exe, @args, '--', @paths;
    die "Kataron: cannot run $exe: $!\n" if $? == -1;
    die "Kataron: static check failed\n" if $?;
}

# Consume only the checker process that just succeeded. No disk cache.
sub _install ($json) {
    require JSON::PP;
    require Cwd;
    my $doc = JSON::PP::decode_json($json);
    die "Kataron: invalid runtime proof response\n"
        unless ref($doc) eq 'HASH' && ($doc->{version} // '') eq '2' && ref($doc->{functions}) eq 'ARRAY';
    my %paths;
    for my $proof ($doc->{functions}->@*) {
        die "Kataron: malformed function proof\n" unless ref($proof) eq 'HASH'
            && !grep { !defined || ref } $proof->@{qw(function file shape)};
        my ($name, $file, $shape) = $proof->@{qw(function file shape)};
        no strict 'refs';
        my $cv = *{$name}{CODE} // next;
        next unless Kataron::Magic::native($cv);
        my $source = B::svref_2object($cv)->FILE;
        next unless $runtime{$source};
        my $actual = $paths{$source} //= Cwd::abs_path($source);
        next unless defined $actual && $actual eq $file;
        my $pads = $proof->{pads};
        if (defined $pads) {
            die "Kataron: malformed pad proof\n" unless ref($pads) eq 'ARRAY' && @$pads
                && !grep { ref($_) ne 'HASH' || !defined $_->{name} } @$pads;
            my ($pkg) = $name =~ /^(.*)::/;
            next unless defined $pkg && Kataron::_owns_scalar_hook($pkg);
        }
        Kataron::Magic::_apply_proof($cv, $name, $shape, $pads);
    }
}

1;
