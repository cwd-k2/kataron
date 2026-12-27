use v5.36;
use Test::More;
use File::Spec;
use Kataron::Dev::Layout;
use Kataron::Dev::Architecture;

for my $file (qw(.github/workflows/docs.yml Cargo.toml ext/profiles.json ext/stdlib/Kataron/Provider/Web.pt src/syntax/native/scan.c perl/t/integration/applications/orders.t tools/hooks/pre-commit tools/hooks/pre-push
        tests/fixtures/rules/example.json ext/lib/Net/Client.pt tools/bench/workspace.rs
        tests/inference/daily/main.rs tests/inference/daily/records.rs tests/fixtures/daily/cost.pl tools/lib/Kataron/Dev/IO.pm tools/t/archive.t)) {
    ok !Kataron::Dev::Layout::problem($file), $file;
}
for my $file (qw(.github/workflows/tests.yaml kataron.rules.json ext/lib/core.json ext/models/X.pt ext/models/web.json src/analysis/web.json
        new-root/model.json src/measure.py editors/vscode/out/kataron.vsix src/demo/kataron.rules.json
        tests/daily.rs perl/t/integration/orders.t tools/archive.pl tools/hooks/post-checkout tools/lib/Kataron/Runtime.pm)) {
    ok Kataron::Dev::Layout::problem($file), "reject $file";
}
my $suite = 'tests/inference/daily/main.rs';
my $targets = [+{name => 'daily', kind => ['test'], src_path => File::Spec->rel2abs($suite)}];
my %files = ($suite => "mod records;\n", 'tests/inference/daily/records.rs' => '', 'tests/common/command.rs' => '');
is_deeply [Kataron::Dev::Layout::suite_errors($targets, \%files)], [], 'registered suite and sibling module';
ok Kataron::Dev::Layout::suite_errors([], \%files), 'unregistered suite';
ok Kataron::Dev::Layout::suite_errors($targets, +{}), 'untracked target';
ok Kataron::Dev::Layout::suite_errors($targets, +{%files, $suite => 'mod other;'}), 'unreferenced test module';
ok Kataron::Dev::Layout::suite_errors($targets, +{%files, 'tests/inference/extra.rs' => ''}), 'missing single-file target';
my @inputs = Kataron::Dev::Layout::inputs('src/models/src/lib.rs', 'include_str!(
    "../../../ext/./stdlib/Kataron/Provider/Core.pt"
)');
is_deeply \@inputs, ['ext/stdlib/Kataron/Provider/Core.pt'], 'multiline relative include';
for my $edge (qw(kataron:emit editor:project emit:editor lsp:emit models:kataron models:types logic:types)) {
    my ($owner, $dep) = map { $_ eq 'kataron' ? $_ : "kataron-$_" } split /:/, $edge;
    my $pkg = +{name => $owner, dependencies => [+{name => $dep, rename => 'helper', optional => 1, path => '.'}]};
    ok Kataron::Dev::Architecture::violations($pkg), "reject renamed dependency $edge";
}
my $dep = +{name => 'kataron-lsp', optional => 1, path => '.', rename => 'server'};
my $pkg = +{name => 'kataron-tools', features => +{}, dependencies => [$dep]};
ok Kataron::Dev::Architecture::violations($pkg), 'missing feature';
$pkg->{features}{lsp} = ['dep:server'];
ok !Kataron::Dev::Architecture::violations($pkg), 'feature uses alias';
$dep->{optional} = 0;
ok Kataron::Dev::Architecture::violations($pkg), 'server must be optional';
ok Kataron::Dev::Architecture::graph('cli', "kataron v1\nlsp-server v1\n"), 'transitive leak';
ok Kataron::Dev::Architecture::graph('default', "kataron v1\n"), 'missing server';
ok !Kataron::Dev::Architecture::graph('cli', "kataron v1\n"), 'minimal';
ok Kataron::Dev::Architecture::boundary('src/analysis/src/ir/op.rs', 'use crate::{index, check};'), 'IR independence';
ok Kataron::Dev::Architecture::boundary('src/emit/src/lib.rs', 'use kataron::signature::contract;'), 'contract ownership';
ok Kataron::Dev::Architecture::boundary('src/editor/src/lib.rs', 'use std::fs;'), 'pure editor';
ok Kataron::Dev::Architecture::boundary('src/project/src/imports.rs', 'use std::process::Command;'), 'pure imports';
ok Kataron::Dev::Architecture::boundary('src/lsp/src/session/buffers.rs', 'impl Server {}'), 'isolated edits';
ok Kataron::Dev::Architecture::boundary('src/lsp/src/session/sources.rs', 'self.analysis.refresh(&self.ws)'), 'session schedules analysis';
ok Kataron::Dev::Architecture::boundary('src/lsp/src/session/watches.rs', 'diagnostics::publish()'), 'separate publication';
done_testing;
