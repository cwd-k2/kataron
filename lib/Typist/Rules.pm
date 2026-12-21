package Typist::Rules;
use v5.40;
use Typist ();
use parent 'Exporter';
use JSON::PP ();
use File::Basename qw(dirname);
use File::Temp ();

our @EXPORT_OK = qw(field_rule call_rule type_rule include_source write_rules rules_json);
sub import ($class, @names) {
    my $pkg = caller;
    if (@names && $names[0] eq '-adapter') {
        shift @names;
        no strict 'refs';
        die "Typist: $pkg already defines import\n" if defined &{"$pkg\::import"};
        *{"$pkg\::import"} = sub { include_source((caller)[1]) };
    }
    $class->export_to_level(1, $class, @names);
}

my @rules;
my %seen;
sub _add ($kind, $module, $name, $options) {
    die "Typist: invalid rule target\n"
        unless $module =~ /\A[A-Za-z_]\w*(?:::[A-Za-z_]\w*)*\z/a
            && $name =~ /\A[A-Za-z_]\w*\z/a;
    die "Typist: reserved rule key\n" if grep { exists $options->{$_} } qw(kind module name);
    my $rule = { kind => $kind, module => $module, name => $name, %$options };
    # Freeze nested values now, including maps reused by a Perl generator.
    my $codec = JSON::PP->new->canonical;
    my $data = $codec->encode($rule);
    push @rules, $codec->decode($data) unless $seen{$data}++;
}

sub field_rule ($module, $name, %options) {
    _add('field', $module, $name, \%options);
}

sub call_rule ($module, $name, $signature, %options) {
    die "Typist: unknown call rule option\n" for grep { $_ ne 'when' } keys %options;
    _add('call', $module, $name, {signature => $signature, %options});
}

sub type_rule ($module, $name, $type) {
    _add('type', $module, $name, {type => $type});
}

# An adapter can include the file using it in a later -check invocation.
sub include_source ($file) { Typist::_dependency($file) }

sub rules_json () {
    return JSON::PP->new->utf8->canonical->pretty->encode({ version => 1, rules => \@rules });
}

sub _registered () { scalar @rules }

# Updating the project manifest is only done by an explicit build step.
sub write_rules ($path = 'typist.rules.json') {
    my $file = File::Temp->new(DIR => dirname($path), UNLINK => 1);
    binmode $file;
    print {$file} rules_json() or die "Typist: cannot write $path: $!";
    close $file or die "Typist: cannot close $path: $!";
    rename $file->filename, $path or die "Typist: cannot replace $path: $!";
}
1;
