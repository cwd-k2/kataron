package Kataron::Rules;
use v5.40;
use Kataron::Compiler ();
use Kataron::Syntax ();
use parent 'Exporter';
use JSON::PP ();
use File::Basename qw(dirname);
use File::Temp ();

our @EXPORT_OK = qw(add_fact add_rule add_goal add_effect add_instance include_source write_rules rules_json);
sub import ($class, @names) {
    my $pkg = caller;
    my $keyword = qr/\A(?:instance|effect|fact|rule|goal)\z/;
    if (my @keywords = grep { /$keyword/ } @names) {
        require Kataron::Keyword;
        Kataron::Keyword::enable(@keywords);
    }
    @names = grep { !/$keyword/ } @names;
    if (@names && $names[0] eq '-adapter') {
        shift @names;
        no strict 'refs';
        die "Kataron: $pkg already defines import\n" if defined &{"$pkg\::import"};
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
    die "Kataron: rule collection ended before CHECK\n"
        if $frozen || ${^GLOBAL_PHASE} ne 'START';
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
    my $clause = { name => "$name", head => _copy($head), body => _copy(\@body) };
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

# Translate type patterns to the same terms the analyzer observes at a call.
# Restrict the shorthand to constructors with an unambiguous normal form.
sub _pattern ($t, $vars) {
    my ($tag, $inner) = @$t;
    return ['effects', [@$t[1..$#$t]]] if $tag eq 'effects';
    if ($tag eq 'var' || $tag eq 'effect_var') {
        $vars->{$inner} = 1;
        return $tag eq 'effect_var' ? ['effects', "?$inner"] : "?$inner";
    }
    return [$tag, _pattern($inner, $vars)] if $tag eq 'array' || $tag eq 'hash';
    return $tag if $tag =~ /\A(?:Any|Never|Undef|Int|Num|Str|Bool)\z/;
    die "Kataron: use rule for a complex instance pattern\n";
}
sub _row ($pred, $vars) {
    my ($name, @types) = @$pred;
    return [$name, map { _pattern($_, $vars) } @types];
}
sub add_instance ($text) {
    return 0 unless _collecting();
    my ($conclusion, @conditions) = Kataron::Syntax::instance($text);
    my (%bound, %used);
    my $head = _row($conclusion, \%bound);
    my @body = map { _row($_, \%used) } @conditions;
    die "Kataron: instance condition has an unbound parameter\n"
        if grep { !$bound{$_} } keys %used;
    return add_fact("instance $text", $head) if !@body && !keys %bound;
    # Restrict generative recursion to the requested shapes. A request
    # creates requests for premises, never evidence for those premises.
    my $want = [want => $head];
    for my $i (0 .. $#body) {
        add_rule "request $i $text", [want => $body[$i]], $want;
    }
    return add_rule "instance $text", $head, $want, @body;
}

# An adapter can include the file using it in a later -check invocation.
sub include_source ($file) { Kataron::Compiler::include_source($file) if _collecting() }

sub rules_json () {
    my $json = JSON::PP->new->utf8->canonical;
    my $rows = join ",\n", map { "    " . $json->encode($_) } @rules{sort keys %rules};
    my $targets = $json->encode([@goals{sort keys %goals}]);
    return qq({\n  "version": 2,\n  "goals": $targets,\n  "rules": [\n$rows\n  ]\n}\n);
}
sub _freeze () { $frozen = 1 }
sub _registered () { scalar(keys %rules) || scalar(keys %goals) }

# Updating the project manifest is only done by an explicit build step.
sub write_rules ($path = 'kataron.rules.json') {
    my $file = File::Temp->new(DIR => dirname($path), UNLINK => 1);
    binmode $file;
    print {$file} rules_json() or die "Kataron: cannot write $path: $!";
    close $file or die "Kataron: cannot close $path: $!";
    rename $file->filename, $path or die "Kataron: cannot replace $path: $!";
}
1;
