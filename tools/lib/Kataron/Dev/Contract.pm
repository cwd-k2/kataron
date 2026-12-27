package Kataron::Dev::Contract;
use v5.36;
use Digest::SHA qw(sha256_hex);
use Kataron::Dev::Contract::Policy ();
use JSON::PP qw(decode_json);
use Kataron::Dev::IO qw(json read_file write_file);

# Bindings are shipped as source so neither build needs the other's toolchain.
sub bindings ($spec) {
    my $version = $spec->{version};
    die "Invalid descriptor version" unless $version =~ /\A[1-9]\d*\z/;
    my $abi = "$version-" . sha256_hex(json($spec));
    my $notice = 'Generated from perl/contract.json by kataron-dev contract. Do not edit.';
    my $rust = "// $notice\npub(crate) const ABI: &str = \"$abi\";\nwire_types! {\n";
    my $pm = "# $notice\npackage Kataron::Contract;\nuse v5.40;\nuse constant ABI => '$abi';\n";
    my $xs = "/* $notice */\n#define K_CONTRACT_ABI \"$abi\"\n";
    $pm .= 'sub assert_abi ($id) { die "Kataron: descriptor ABI mismatch\n" unless $id eq ABI }' . "\n";
    my %nodes = $spec->{nodes}->%*;
    my @atoms = $spec->{atoms}->@*;
    my %seen;
    my (@patterns, @widths);
    for my $tag (@atoms, sort keys %nodes) {
        die "Bad descriptor tag $tag" if $tag !~ /\A[A-Za-z]\w*\z/ || $seen{lc $tag}++;
        my $variant = join '', map { ucfirst lc } split /_/, $tag;
        my @fields = @{$nodes{$tag} // []};
        my $arity = 1 + @fields;
        my $test = "== $arity";
        my (@names, %fields_seen);
        for my $i (1..@fields) {
            my $field = $fields[$i-1];
            die "Invalid descriptor field" unless $field =~ /\A([a-z]\w*)([?*]?)\z/;
            my ($name, $mode) = ($1, $2);
            die "Variable field must be last" if $mode && $i != @fields;
            die "Duplicate field $name" if $fields_seen{$name}++;
            push @names, $name;
            my $read = $mode eq '*' ? '@$d['.$i.'..$#$d]' : '$d->['.$i.']';
            $pm .= "sub \L$tag\E_$name (\$d) { $read }\n";
            $test = ">= $arity" if $mode eq '*';
            $test = "== $arity || \@\$d == $i" if $mode eq '?';
        }
        $rust .= "    $variant => \"$tag\" (" . join(', ', @names) . ")\n";
        $pm .= "sub is_\L$tag\E (\$d) { \$d->[0] eq '$tag' }\n";
        push @patterns, "    return \@\$d $test if \$tag eq '$tag';";
        if (exists $nodes{$tag}) {
            my $width = $test =~ s/\@\$d/n/gr;
            push @widths, "    if (strEQ(tag, K_TAG_\U$tag\E)) return n $width;";
        }
        $xs .= "#define K_TAG_\U$tag\E \"$tag\"\n";
    }
    $rust .= "}\n";
    # A record's values are untagged pairs, separate from the native
    # packed triplets that repeat the key during accelerated matching.
    my @field = $spec->{field}->@*;
    die "Invalid record field" unless join(' ', sort @field) eq 'optional value';
    $rust .= "record_field!(" . join(', ', @field) . ");\n";
    for my $i (0..$#field) {
        $pm .= "sub field_$field[$i] (\$f) { \$f->[$i] }\n";
    }
    my $atoms = join '|', @atoms;
    $pm .= "sub atom (\$tag) { \$tag =~ /\\A(?:$atoms)\\z/ }\n";
    $pm .= 'sub valid ($d) {
    return 0 unless ref($d) eq "ARRAY" && defined $d->[0];
    my $tag = $d->[0];
' . join("\n", @patterns) . "\n    return 0;\n}\n";
    $pm .= 'sub kind ($d) { $d->[0] }' . "\n";
    $xs .= "static bool k_atom(const char *s) {\n    return "
        . join(" ||\n           ", map { "strEQ(s, K_TAG_\U$_\E)" } @atoms) . ";\n}\n";
    $xs .= "static bool k_source_shape(const char *tag, SSize_t n) {\n"
        . join("\n", @widths) . "\n    return FALSE;\n}\n";
    # Native nodes keep the original descriptor for the shared fallback.
    $xs .= "enum { K_NODE_TAG, K_NODE_SOURCE, K_NODE_PAYLOAD };\n";
    $pm .= 'sub native ($source, @payload) { [$source->[0], $source, @payload] }' . "\n";
    for my $tag (sort keys $spec->{native}->%*) {
        die "Unknown native node $tag" unless $nodes{$tag};
        my @fields = $spec->{native}{$tag}->@*;
        my %unique;
        die "Invalid native layout for $tag" if !@fields
            || grep { !/\A[a-z]\w*\z/ || $unique{$_}++ } @fields;
        my $label = uc $tag;
        $xs .= "enum { ".join(', ', map { "K_$label\_\U$_\E" } @fields)
            . ", K_$label\_WIDTH };\n";
        $pm .= "sub native_$tag (%fields) { \@fields{qw(@fields)} }\n";
    }
    my ($dispatch, $attributes, $ops) = Kataron::Dev::Contract::Policy::generate($spec);
    $rust .= $dispatch;
    $pm .= $attributes;
    $xs .= $ops;
    return +{
        'src/emit/src/schema/wire.rs' => $rust,
        'perl/lib/Kataron/Contract.pm' => $pm."1;\n",
        'perl/xs/magic/contract.h' => $xs,
    };
}

sub run ($options) {
    my $outputs = bindings(decode_json(read_file('perl/contract.json')));
    for my $path (sort keys %$outputs) {
        if ($options->{check}) {
            die "$path is stale. Run perl tools/bin/kataron-dev contract\n"
                unless -f $path && read_file($path) eq $outputs->{$path};
        } else {
            write_file($path, $outputs->{$path});
        }
    }
}
1;
