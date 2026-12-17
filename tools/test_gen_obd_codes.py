import json
import unittest

from gen_obd_codes import generate, render


class CatalogueTest(unittest.TestCase):
    entry = {"code": "P0001", "title": {"en": "Example"}, "description": {"en": "Example"}}

    def test_sorted(self):
        data = render([{**self.entry, "code": "U0001"}, self.entry])
        self.assertEqual(list(json.loads(data)), ["P0001", "U0001"])

    def test_rejects_invalid_or_duplicate_data(self):
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            generate(b"[]", "wrong")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            render([self.entry, self.entry])
        for bad in ({"title": {}}, {"code": "PXXXX"}, {"symptoms": {}},
                    {"common_causes": [{"likelihood": "maybe"}]}):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                render([{**self.entry, **bad}])
