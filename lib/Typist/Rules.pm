package Typist::Rules;
use v5.40;
use Typist ();
use parent 'Exporter';
use JSON::PP ();
use File::Basename qw(dirname);
use File::Temp ();

our @EXPORT_OK = qw(fact rule goal call_rule type_rule include_source write_rules rules_json);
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

my (%rules, %goals);
my $frozen;
# A late require still executes its BEGIN and UNITCHECK. Leave the initial
# analysis snapshot intact and allow the runtime module to load normally.
sub _collecting () {
    return 0 if ${^GLOBAL_PHASE} =~ /\A(?:INIT|RUN|END|DESTRUCT)\z/;
    die "Typist: rule collection ended before CHECK\n"
        if $frozen || ${^GLOBAL_PHASE} ne 'START';
    return 1;
}
sub _copy ($x) {
    # The portable language has exactly two term shapes. Copy mutable input now.
    return [map { _copy($_) } @$x] if ref($x) eq 'ARRAY';
    die "Typist: expected a string or list term\n" if !defined($x) || ref($x);
    return "$x";
}
sub rule ($name, $head, @body) {
    return 0 unless _collecting();
    die "Typist: expected a name and nonempty judgments\n"
        if !defined($name) || !length($name) || grep { ref($_) ne 'ARRAY' || !@$_ } ($head, @body);
    my $clause = { name => "$name", head => _copy($head), body => _copy(\@body) };
    my $json = JSON::PP->new->canonical;
    die "Typist: conflicting rule $name\n"
        if exists($rules{$name}) && $json->encode($rules{$name}) ne $json->encode($clause);
    $rules{$name} = $clause;
    return 1;
}
sub fact ($name, $head) { rule($name, $head) }
sub goal ($head) {
    return 0 unless _collecting();
    my $term = _copy($head);
    $goals{JSON::PP->new->encode($term)} = $term;
    return 1;
}
sub call_rule ($module, $name, $signature, %options) {
    die "Typist: unknown call rule option\n" for grep { $_ ne 'when' } keys %options;
    my $key = "$module\::$name";
    my $call = ['call', $key];
    rule "recognize/$key", ['recognize'], $call;
    if (my $when = $options{when}) {
        die "Typist: invalid literal condition\n"
            unless ref($when) eq 'ARRAY' && @$when == 2 && $when->[0] =~ /\A[0-9]+\z/;
        rule "case/$key/$$when[0]/$$when[1]", ['signature', $module, $signature],
            $call, ['literal', @$when];
    } else {
        rule "default/$key", ['fallback', $module, $signature], $call;
    }
}
sub type_rule ($module, $name, $type) {
    fact "type/$module/$name", ['alias', $module, $name, $type];
}

# An adapter can include the file using it in a later -check invocation.
sub include_source ($file) { Typist::_dependency($file) if _collecting() }

sub rules_json () {
    my $json = JSON::PP->new->utf8->canonical;
    my $rows = join ",\n", map { "    " . $json->encode($_) } @rules{sort keys %rules};
    my $targets = $json->encode([@goals{sort keys %goals}]);
    return qq({\n  "version": 2,\n  "goals": $targets,\n  "rules": [\n$rows\n  ]\n}\n);
}
sub _freeze () { $frozen = 1 }
sub _registered () { scalar(keys %rules) || scalar(keys %goals) }

# Updating the project manifest is only done by an explicit build step.
sub write_rules ($path = 'typist.rules.json') {
    my $file = File::Temp->new(DIR => dirname($path), UNLINK => 1);
    binmode $file;
    print {$file} rules_json() or die "Typist: cannot write $path: $!";
    close $file or die "Typist: cannot close $path: $!";
    rename $file->filename, $path or die "Typist: cannot replace $path: $!";
}
1;
