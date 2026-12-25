package Kataron::Dev::ExampleRules;
use v5.36;

# Providers register in START. Loading them after dispatch would silently
# produce an empty manifest, so give the generator its own compilation unit.
sub run ($args) {
    exec $^X, 'tools/examples/rules.pl', ($args->{output} // 'example/extension/kataron.rules.json') or die $!;
}
1;
