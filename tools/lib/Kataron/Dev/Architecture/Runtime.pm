package Kataron::Dev::Architecture::Runtime;
use v5.36;
use Kataron::Dev::IO qw(capture read_file);

# Paths determine owners. Dependencies include late requires, parent classes,
# named adapters and fully qualified calls that have no corresponding use.
my %allowed = (
    Kataron => [qw(Checked Boundary)],
    Checked => [qw(Kataron Compiler Magic)],
    Compiler => [],
    'Meta::Type' => [],
    'Meta::Seq' => [],
    'Meta::Row' => [],
    Rules => [],
    'Rules::For' => [qw(Rules Rules::Types Rules::Types::DSL)],
    TypeLibrary => [qw(Rules Rules::Types::DSL)],
    'Rules::Types::DSL' => [qw(Rules::Types Rules::Types::Value)],
    'Rules::Types' => [qw(Rules Rules::Types::Value)],
    'Rules::Types::Value' => [],
    'Provider::Attributes' => ['Rules'],
    'Provider::Moo' => [qw(Rules Provider::Attributes)],
    'Provider::Mouse' => [qw(Rules Provider::Attributes)],
    'Provider::Objects' => [qw(Provider::Attributes Provider::Moo Provider::Mouse)],
    # Adapter package names appear as import evidence in generated rules.
    'Provider::TypeTiny' => [qw(Rules Adapter::TypeTiny Adapter::Mouse)],
    'Adapter::TypeTiny' => [qw(Boundary Contract Adapter::Mouse)],
    'Adapter::Mouse' => [],
    Contract => [],
    Boundary => [qw(Contract Boundary::Matcher Boundary::Value)],
    'Boundary::Matcher' => ['Contract'],
    'Boundary::Value' => [],
    Runtime => [qw(Kataron Contract Magic Runtime::Attributes Runtime::Boundary
                   Runtime::Plans Runtime::Scalar Runtime::Variants)],
    'Runtime::Attributes' => [qw(Contract Runtime::Plans Runtime::Boundary Runtime::Scalar Runtime::Registry)],
    'Runtime::Boundary' => [qw(Boundary Magic Runtime::Variants)],
    'Runtime::Descriptor' => ['Contract'],
    'Runtime::Optree' => [qw(Magic Runtime::Registry)],
    'Runtime::Plans' => [qw(Magic Runtime::Optree Runtime::Descriptor Runtime::Registry)],
    'Runtime::Proof' => [qw(Magic Runtime::Attributes Runtime::Proof::Response)],
    'Runtime::Proof::Response' => [],
    'Runtime::Registry' => [],
    'Runtime::Scalar' => ['Boundary'],
    'Runtime::Variants' => [qw(Magic Runtime::Registry)],
);

my %includes = (
    'Kataron.xs' => [qw(EXTERN.h perl.h XSUB.h xs/keywords.h xs/source.h xs/source.xsi
        xs/magic/contract.h xs/magic/value.h xs/magic/contracts.h xs/magic/code.h
        xs/magic/optree.h xs/magic.xsi)],
    'xs/keywords.h' => ['cursor.h'],
    'xs/magic/code.h' => [qw(proof.h pads.h witness.h)],
    map { ("xs/$_" => []) } qw(source.h source.xsi magic.xsi magic/value.h magic/contract.h
        magic/contracts.h magic/pads.h magic/proof.h magic/witness.h magic/optree.h)
);
my %callbacks = (
    'xs/keywords.h' => [qw(_extractor _match _unresolved)],
    'xs/magic/code.h' => [qw(Runtime::current Runtime::parameters)],
    'xs/magic/contracts.h' => ['Runtime::Boundary::match_native'],
    'xs/magic.xsi' => ['Magic'],
);

sub perl_edges ($path, $text) {
    my ($name) = $path =~ m{^perl/lib/(Kataron(?:/\w+)*)\.pm$};
    return "unowned Perl file $path" unless $name;
    $name =~ s{/}{::}g;
    my $owner = $name =~ s/^Kataron:://r;
    return "unowned package $name" unless exists $allowed{$owner};
    return "expected package $name" unless $text =~ /^package\s+\Q$name\E\s*;/m;
    my %permitted = map { $_ => 1 } $owner, $allowed{$owner}->@*;
    my %edges;
    $text =~ s/^\s*#.*$//mg;
    $text =~ s{\b(Kataron(?:/\w+)+)\.pm\b}{$1 =~ s{/}{::}gr}ge;
    while ($text =~ /\b(Kataron(?:::\w+)+)\b|\b(?:use|require)\s+(Kataron)\b(?!::)/g) {
        my $dep = $1 // $2;
        $dep =~ s/::[a-z_]\w*$//;
        $dep =~ s/^Kataron:://;
        $edges{$dep} = 1;
    }
    my @errors = map { "$owner cannot depend on $_" } grep { !$permitted{$_} } sort keys %edges;
    push @errors, "$owner cannot load a runtime adapter" if $owner =~ /^Provider::/
        && $text =~ /\b(?:use|require)\s+['"]?Kataron::Adapter::/;
    push @errors, "$owner cannot perform I/O" if $owner =~ /^(?:Contract|Boundary\b|Runtime::(?:Descriptor|Registry))/
        && $text =~ /\b(?:open|system|exec|readpipe|sysread|syswrite)\b/;
    return @errors;
}

sub xs_edges ($path, $text) {
    my $file = $path =~ s{^perl/}{}r;
    return "unowned XS file $file" unless exists $includes{$file};
    my %permitted = map { $_ => 1 } $includes{$file}->@*;
    my %calls = map { $_ => 1 } @{$callbacks{$file} // []};
    my @errors;
    while ($text =~ /^\s*(?:\#\s*include\s*|INCLUDE:\s*)["<]?([^">\s]+)/mg) {
        push @errors, "$file cannot include $1" unless $permitted{$1};
    }
    while ($text =~ /\bKataron::([\w:]+)/g) {
        push @errors, "$file cannot reference $1" unless $calls{$1};
    }
    # XS is compiled as one translation unit. Includes alone cannot detect
    # calls across the boundary between the stock scanner and Magic.
    push @errors, "$file crosses XS backend boundary"
        if ($file =~ m{^xs/magic} && $text =~ /\bkt_\w+/)
        || ($file =~ m{^xs/(?:keywords|source)} && $text =~ /\bk_\w+/);
    return @errors;
}

sub violations () {
    my @errors;
    for my $path (split /\0/, capture(qw(git ls-files -z -- perl/lib perl/xs perl/Kataron.xs))) {
        my $check = $path =~ m{^perl/lib/} ? \&perl_edges : \&xs_edges;
        push @errors, map { "$path: $_" } $check->($path, read_file($path));
    }
    return @errors;
}
1;
