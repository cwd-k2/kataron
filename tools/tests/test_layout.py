import unittest

from tools.check_layout import embedded_inputs, problem


class LayoutTests(unittest.TestCase):
    def test_include_paths_follow_the_rust_source(self):
        text = 'include_str!(\n  "../../../ext/./models/core.json"\n)'
        self.assertEqual(list(embedded_inputs("src/models/src/catalog.rs", text)), ["ext/models/core.json"])

    def test_owners(self):
        for path in ("Cargo.toml", "ext/models/web.json", "src/syntax/native/scan.c", "perl/t/orders.t",
                     "example/extension/kataron.rules.json", "ext/lib/Net/Client.pt",
                     "tools/bench/workspace.rs", "tests/fixtures/daily/cost.pl"):
            self.assertIsNone(problem(path), path)

    def test_drift(self):
        for path in ("kataron.rules.json", "ext/lib/core.json", "ext/models/X.pt", "src/analysis/web.json", "new-root/model.json", "src/measure.py",
                     "perl/blib/lib/Kataron.pm", "ext/lib/Test.pm", "tools/data.tar.gz",
                     "editors/vscode/out/kataron.vsix", "src/demo/kataron.rules.json"):
            self.assertIsNotNone(problem(path), path)
