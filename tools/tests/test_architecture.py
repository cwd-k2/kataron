import unittest

from tools.check_architecture import violations


class ArchitectureTests(unittest.TestCase):
    def test_renaming_does_not_allow_cross_layer_imports(self):
        for owner, dependency in [
            ("kataron", "kataron-emit"),
            ("kataron-editor", "kataron-project"),
            ("kataron-emit", "kataron-editor"),
            ("kataron-lsp", "kataron-emit"),
            ("kataron-models", "kataron"),
            ("kataron-logic", "kataron-types"),
        ]:
            dep = {"name": dependency, "path": "local", "rename": "helper", "optional": True}
            self.assertTrue(list(violations({"name": owner, "dependencies": [dep], "features": {}})))

    def test_optional_server_requires_explicit_feature(self):
        dep = {"name": "kataron-lsp", "path": "local", "optional": True}
        tools = {"name": "kataron-tools", "dependencies": [dep], "features": {}}
        self.assertTrue(list(violations(tools)))
        tools["features"]["lsp"] = ["dep:kataron-lsp"]
        self.assertFalse(list(violations(tools)))
        dep["optional"] = False
        self.assertTrue(list(violations(tools)))
