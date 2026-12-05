#!/usr/bin/env python3
# XRef — tests for the command reference recorder
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import record  # noqa: E402


class NormalizeTests(unittest.TestCase):
    def test_strips_only_line_end_whitespace_and_trailing_empty_lines(self):
        raw = "  void f() {\t\n\n    x = 1;   \n  }\n\n\n"
        self.assertEqual(record.normalize(raw), "  void f() {\n\n    x = 1;\n  }")

    def test_keeps_leading_and_inner_whitespace(self):
        raw = '0x10  "a  b "  \n\t- item\n'
        self.assertEqual(record.normalize(raw), '0x10  "a  b "\n\t- item')

    def test_empty_and_blank_output_become_empty(self):
        self.assertEqual(record.normalize(""), "")
        self.assertEqual(record.normalize(" \n\n"), "")

    def test_provenance_states_the_normalization(self):
        self.assertIn("whitespace at the end of each line", record.NORMALIZATION)
        self.assertIn("empty lines at the end", record.NORMALIZATION)
        self.assertNotIn("Output is unchanged;", record.NORMALIZATION)

    def test_provenance_names_the_two_builds_changes_takes_as_paths(self):
        with tempfile.TemporaryDirectory() as held:
            inputs = Path(held)
            for name in ("xref-0.6.0", "xref-0.7.0", "rg"):
                (inputs / name).touch()
            page = "```console\n$ sudo xref changes --top 3 ./xref-0.6.0 xref-0.7.0\n```\n"
            text = record.provenance("true", inputs, "a development build", page)
        self.assertIn("`xref-0.6.0` =", text)
        self.assertIn("`xref-0.7.0` =", text)
        self.assertNotIn("ripgrep", text)

    def test_provenance_names_a_build_given_by_its_absolute_path_in_the_inputs_directory(self):
        with tempfile.TemporaryDirectory() as held:
            inputs = Path(held) / "inputs"
            (inputs / "release").mkdir(parents=True)
            # An input may be a link to a file kept elsewhere under another name.
            (inputs / "release" / "xref").touch()
            (inputs / "xref-0.6.0").symlink_to("release/xref")
            (inputs / "xref-0.7.0").touch()
            # The second build is a file of the same name in another directory: not an input.
            page = f"$ xref changes {inputs}/xref-0.6.0 {held}/elsewhere/xref-0.7.0\n"
            text = record.provenance("true", inputs, "a development build", page)
            linked = record.provenance("true", inputs, "a development build", "$ xref changes ./xref-0.6.0 xref-0.7.0\n")
        self.assertIn("`xref-0.6.0` =", text)
        self.assertNotIn("`xref-0.7.0` =", text)
        self.assertIn("`xref-0.6.0` =", linked)
        self.assertIn("`xref-0.7.0` =", linked)

    def test_provenance_reads_the_command_of_a_block_and_not_its_recorded_output(self):
        # The output of the example holds two lines that look like commands: one names another
        # binary, one has a quote that is never closed.
        page = (
            "<!-- xref:run -->\n```console\n$ xref changes xref-0.6.0 xref-0.7.0\n"
            "$ xref strings -b rg\n$ xref changes \"left open\n```\n<!-- /xref -->\n"
            "<!-- xref:provenance -->\n<!-- /xref -->\n"
        )
        self.assertEqual(record.commands(page), "$ xref changes xref-0.6.0 xref-0.7.0")
        with tempfile.TemporaryDirectory() as held:
            inputs = Path(held)
            for name in ("xref-0.6.0", "xref-0.7.0", "rg"):
                (inputs / name).touch()
            text = record.provenance("true", inputs, "a development build", record.commands(page))
        self.assertIn("`xref-0.7.0` =", text)
        self.assertNotIn("ripgrep", text)


if __name__ == "__main__":
    unittest.main()
