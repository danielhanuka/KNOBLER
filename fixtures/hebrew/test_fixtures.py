"""Validate the shared Hebrew corpus and catalog with the Python standard library."""

import json
from pathlib import Path
import re
import unicodedata
import unittest

FIXTURES = Path(__file__).resolve().parent
SCHEMA = FIXTURES.parents[1] / "contracts" / "kcp-v0.schema.json"
BIDI_CONTROLS = frozenset("\u061c\u200e\u200f\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069")
SGR = re.compile(r"\x1b\[[0-9;]*m")


def read_json(path):
    def unique_keys(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f"duplicate JSON key in {path}: {key}")
            result[key] = value
        return result

    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_keys)


def first_strong(text):
    for character in text:
        bidi_class = unicodedata.bidirectional(character)
        if bidi_class in {"R", "AL"}:
            return "rtl"
        if bidi_class == "L":
            return "ltr"
    raise ValueError(f"fixture has no strong character: {text!r}")


def expected_direction(fixture):
    surface = fixture["surface"]
    logical = fixture["logical"]
    if surface in {"code", "diff", "terminal"}:
        return "ltr"
    if surface == "list":
        return [first_strong(item) for item in logical.splitlines()]
    if surface == "table":
        return [[first_strong(cell) for cell in row.split("\t")] for row in logical.splitlines()]
    if surface == "chat":
        return first_strong(logical)
    raise ValueError(f"unknown fixture surface: {surface}")


class HebrewFixturesTest(unittest.TestCase):
    def test_corpus(self):
        corpus = read_json(FIXTURES / "corpus.json")
        self.assertEqual(corpus["version"], 1)
        fixtures = corpus["fixtures"]
        ids = [fixture["id"] for fixture in fixtures]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(
            {fixture["surface"] for fixture in fixtures},
            {"chat", "list", "table", "code", "diff", "terminal"},
        )
        for fixture in fixtures:
            with self.subTest(fixture=fixture["id"]):
                logical = fixture["logical"]
                utf8 = logical.encode("utf-8")
                self.assertTrue(logical)
                self.assertFalse(BIDI_CONTROLS.intersection(logical))
                self.assertEqual(utf8, bytes.fromhex(fixture["copy_utf8_hex"]))
                self.assertEqual(fixture["direction"], expected_direction(fixture))
                self.assertTrue(fixture["visual"].strip())
                previous_end = 0
                for span in fixture["isolates"]:
                    start, end = span["start_utf8"], span["end_utf8"]
                    self.assertTrue(previous_end <= start < end <= len(utf8))
                    utf8[:start].decode("utf-8")
                    utf8[:end].decode("utf-8")
                    previous_end = end
                if fixture["surface"] == "terminal":
                    terminal_input = fixture["terminal_input"]
                    self.assertRegex(terminal_input, SGR)
                    self.assertEqual(logical, SGR.sub("", terminal_input))

    def test_catalog_covers_kcp(self):
        schema = read_json(SCHEMA)["$defs"]
        catalog = read_json(FIXTURES / "messages.json")
        self.assertEqual(catalog["version"], 1)
        self.assertEqual(catalog["locale"], "he")
        self.assertEqual(set(catalog["errors"]), set(schema["ErrorKind"]["enum"]))
        self.assertLessEqual(set(schema["TaskState"]["enum"]), set(catalog["terms"]))

    def test_catalog_messages(self):
        catalog = read_json(FIXTURES / "messages.json")
        for key, error in catalog["errors"].items():
            with self.subTest(error=key):
                self.assertEqual(set(error), {"happened", "preserved", "next"})
                for value in error.values():
                    self.assertRegex(value, "[א-ת]")
                    self.assertFalse(BIDI_CONTROLS.intersection(value))
        for key, term in catalog["terms"].items():
            with self.subTest(term=key):
                self.assertIn("label", term)
                self.assertLessEqual(set(term), {"label", "first_use"})
                for value in term.values():
                    self.assertRegex(value, "[א-ת]")
                    self.assertFalse(BIDI_CONTROLS.intersection(value))


if __name__ == "__main__":
    unittest.main()
