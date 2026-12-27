package Kataron::Rules;
use v5.40;
use parent 'Exporter';
use JSON::PP ();
use File::Basename qw(dirname);
use File::Temp ();

our @EXPORT_OK = qw(add_fact add_rule add_goal add_effect write_rules rules_json);
my (%rules, %goals);

sub _collecting () {
    return 0 if ${^GLOBAL_PHASE} =~ /\A(?:INIT|RUN|END|DESTRUCT)\z/;
    die "Kataron: rule collection ended before CHECK\n" if ${^GLOBAL_PHASE} ne 'START';
    return 1;
}
sub _copy ($x) {
    # The portable language has exactly two term shapes. Copy mutable input now.
    return [map { _copy($_) } @$x] if ref($x) eq 'ARRAY';
    die "Kataron: expected a string or list term\n" if !defined($x) || ref($x);
    return "$x";
}
sub add_rule ($name, $head, @body) {
    return 0 unless _collecting();
    die "Kataron: expected a name and nonempty judgments\n"
        if !defined($name) || !length($name) || grep { ref($_) ne 'ARRAY' || !@$_ } ($head, @body);
    my $clause = +{ name => "$name", head => _copy($head), body => _copy(\@body) };
    my $json = JSON::PP->new->canonical;
    die "Kataron: conflicting rule $name\n"
        if exists($rules{$name}) && $json->encode($rules{$name}) ne $json->encode($clause);
    $rules{$name} = $clause;
    return 1;
}
sub add_effect (@labels) {
    return 0 unless _collecting();
    die "Kataron: expected effect labels\n"
        if !@labels || grep { !defined($_) || ref($_) || !/\A[A-Z][A-Za-z0-9_]*\z/ } @labels;
    add_fact("effect $_", ['effect', $_]) for @labels;
    return 1;
}
sub add_fact ($name, $head) { add_rule($name, $head) }
sub add_goal ($head) {
    return 0 unless _collecting();
    die "Kataron: expected a closed judgment\n" unless ref($head) eq 'ARRAY' && @$head;
    my $term = _copy($head);
    $goals{JSON::PP->new->encode($term)} = $term;
    return 1;
}

sub rules_json () {
    my $json = JSON::PP->new->utf8->canonical;
    my $rows = join ",\n", map { "    " . $json->encode($_) } @rules{sort keys %rules};
    my $targets = $json->encode([@goals{sort keys %goals}]);
    return qq({\n  "version": 2,\n  "goals": $targets,\n  "rules": [\n$rows\n  ]\n}\n);
}

# Updating the project manifest is only done by an explicit build step.
sub write_rules ($path = 'kataron.rules.json') {
    my $file = File::Temp->new(DIR => dirname($path), UNLINK => 1);
    binmode $file;
    print {$file} rules_json() or die "Kataron: cannot write $path: $!";
    close $file or die "Kataron: cannot close $path: $!";
    rename $file->filename, $path or die "Kataron: cannot replace $path: $!";
}
1;
