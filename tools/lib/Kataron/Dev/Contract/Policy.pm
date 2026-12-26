package Kataron::Dev::Contract::Policy;
use v5.36;

# The emitter chooses the wrapper before compilation. XS independently
# validates the resulting ops, including ops introduced by Perl itself.
sub generate ($spec) {
    my $policy = $spec->{policy};
    my %atoms = map { $_ => 1 } $spec->{atoms}->@*;
    my $rust = "runtime_policy! {\n";
    for my $role (qw(slots proof brands)) {
        my @types = $policy->{$role}->@*;
        my %seen;
        die "Invalid $role types" if !@types || grep { !$atoms{$_} || $seen{$_}++ } @types;
        $rust .= "    $role [".join(', ', @types)."]\n";
    }
    my %ops = $policy->{wrapper_ops}->%*;
    my @nodes = sort keys %ops;
    die "Invalid native operation" if !@nodes || grep {
        !/\A[a-z][a-z_]*\z/ || $ops{$_} !~ /\AOP_[A-Z0-9_]+\z/
    } @nodes;
    $rust .= "    wrapper [".join(', ', map { qq{"$_"} } @nodes)."]\n}\n";
    my $slots = join '|', $policy->{slots}->@*;
    my $perl = "sub slot_type (\$tag) { \$tag =~ /\\A(?:$slots)\\z/ }\n";
    my $fallback = join " ||\n           ", map { "op == $ops{$_}" } @nodes;
    my $brands = join ', ', map { "K_TAG_\U$_" } $policy->{brands}->@*;
    my $xs = <<"C";
static bool k_requires_wrapper(unsigned op) {
    return $fallback;
}
static const char *const k_brand_types[] = { $brands };
/* Zero selects unwrap. Constructor IDs index this private table from one. */
static unsigned k_brand_index(const char *kind) {
    for (unsigned i = 0; i < C_ARRAY_LENGTH(k_brand_types); ++i)
        if (strEQ(kind, k_brand_types[i])) return i + 1;
    return 0;
}
C
    return ($rust, $perl, $xs);
}
1;
