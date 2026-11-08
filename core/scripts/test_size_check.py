#!/usr/bin/env python3
"""Tests for size-check.py (CORE-014), on made-up sizes and small temporary files.

  python3 core/scripts/test_size_check.py
"""

import importlib.util
import tempfile
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location("size_check", Path(__file__).with_name("size-check.py"))
size = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(size)

MB = 1_000_000


class Evaluate(unittest.TestCase):
    def test_growth_up_to_the_limit_passes(self):
        ok, rows = size.evaluate({"android/x86_64/lib.so": 10 * MB}, {"android/x86_64/lib.so": 16 * MB})
        self.assertTrue(ok)
        self.assertEqual(rows[0][4], "ok")

    def test_growth_over_the_limit_fails(self):
        ok, rows = size.evaluate({"android/x86_64/lib.so": 10 * MB}, {"android/x86_64/lib.so": 16 * MB + 1})
        self.assertFalse(ok)
        self.assertIn("TOO BIG", rows[0][4])

    def test_each_architecture_is_judged_alone(self):
        base = {"android/arm64-v8a/lib.so": 10 * MB, "android/x86_64/lib.so": 10 * MB}
        ok, rows = size.evaluate(base, {"android/arm64-v8a/lib.so": 13 * MB, "android/x86_64/lib.so": 17 * MB})
        self.assertFalse(ok)
        self.assertEqual([r[4][:3] for r in rows], ["ok", "TOO"])

    def test_shrinking_passes(self):
        ok, _ = size.evaluate({"ios/arm64/lib.a": 40 * MB}, {"ios/arm64/lib.a": 1 * MB})
        self.assertTrue(ok)

    def test_a_file_with_no_baseline_is_new_and_passes(self):
        ok, rows = size.evaluate({}, {"tvos/arm64/lib.a": 99 * MB})
        self.assertTrue(ok)
        self.assertEqual(rows[0][4], "new")

    def test_baseline_rows_not_measured_are_skipped(self):
        ok, rows = size.evaluate({"ios/arm64/lib.a": 1, "android/x86_64/lib.so": 1}, {"ios/arm64/lib.a": 1})
        self.assertTrue(ok)
        self.assertEqual([r[0] for r in rows], ["ios/arm64/lib.a"])


class CommandLine(unittest.TestCase):
    def test_measure_check_and_update(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            lib = d / "lib.so"
            lib.write_bytes(b"x" * 1000)
            measured, baseline = d / "measured.tsv", d / "baseline.tsv"
            self.assertEqual(size.main(["", "measure", str(measured), f"android/x86_64/lib.so={lib}"]), 0)
            self.assertEqual(size.read_tsv(measured), {"android/x86_64/lib.so": 1000})
            self.assertEqual(size.main(["", "check", str(baseline), str(measured)]), 0)  # no baseline yet
            self.assertEqual(size.main(["", "update", str(baseline), str(measured)]), 0)
            self.assertTrue(baseline.read_text().startswith("# CORE-014"))
            lib.write_bytes(b"x" * (1000 + size.LIMIT_BYTES + 1))
            size.main(["", "measure", str(measured), f"android/x86_64/lib.so={lib}"])
            self.assertEqual(size.main(["", "check", str(baseline), str(measured)]), 1)

    def test_a_bad_key_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(size.main(["", "measure", f"{d}/m.tsv", "lib.so=/dev/null"]), 2)


if __name__ == "__main__":
    unittest.main()
