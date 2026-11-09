#!/usr/bin/env python3
"""Tests for abi-check.py (CORE-101), on small made-up Swift surfaces.

  python3 core/scripts/test_abi_check.py
"""

import importlib.util
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location("abi_check", Path(__file__).with_name("abi-check.py"))
abi = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(abi)


def flat_enum(name, cases, raw=True):
    """The Swift UniFFI 0.32 writes for an enum of plain names, already stripped.

    `cases` is a list of (case, raw value); the wire number is always the place from 1.
    """
    head = f"public enum {name}: UInt16, Equatable, Hashable {{" if raw else f"public enum {name}: Equatable, Hashable {{"
    lines = [head]
    lines += [f"    case {c} = {v}" if raw else f"    case {c}" for c, v in cases]
    lines += [
        "}",
        f"public struct FfiConverterType{name}: FfiConverterRustBuffer {{",
        f"    typealias SwiftType = {name}",
        f"    public static func read(from buf: inout (data: Data, offset: Data.Index)) throws -> {name} {{",
        "        let variant: Int32 = try readInt(&buf)",
        "        switch variant {",
    ]
    lines += [f"        case {i}: return .{c}" for i, (c, _) in enumerate(cases, 1)]
    lines += [
        "        default: throw UniffiInternalError.unexpectedEnumCase",
        "        }",
        "    }",
        f"    public static func write(_ value: {name}, into buf: inout [UInt8]) {{",
        "        switch value {",
    ]
    for i, (c, _) in enumerate(cases, 1):
        lines += [f"        case .{c}:", f"            writeInt(&buf, Int32({i}))"]
    lines += ["        }", "    }", "}"]
    return lines


def data_enum(name, cases):
    """An enum whose cases have fields: no raw values, only the order."""
    lines = [f"public enum {name}: Equatable, Hashable {{"]
    for c in cases:
        lines += [f"    case {c}(item: String", "    )"]
    lines += [
        "}",
        f"public struct FfiConverterType{name}: FfiConverterRustBuffer {{",
        f"    public static func read(from buf: inout (data: Data, offset: Data.Index)) throws -> {name} {{",
        "        switch variant {",
    ]
    for i, c in enumerate(cases, 1):
        lines += [f"        case {i}: return .{c}(item: try FfiConverterString.read(from: &buf)", "        )"]
    lines += ["        }", "    }", "}"]
    return lines


def numbered(*names):
    return [(n, i) for i, n in enumerate(names, 1)]


BASE_ENUM = numbered("badServerAddress", "storeFailed", "authLocked")
BASE = ["== core_api.swift", "import Foundation"] + flat_enum("ErrorCode", BASE_ENUM) + data_enum("Action", ["startOver", "playAgain"])


def run(abi_now, body, base_abi=(1, 5), base_body=BASE):
    return abi.evaluate(abi_now, body, (base_abi, base_body))


class StableNumbers(unittest.TestCase):
    def test_unchanged_surface_passes(self):
        ok, msgs = run((1, 5), BASE)
        self.assertTrue(ok, msgs)

    def test_appending_a_code_with_a_new_number_is_minor(self):
        body = BASE[:2] + flat_enum("ErrorCode", BASE_ENUM + [("authForbidden", 4)]) + BASE[2 + len(flat_enum("ErrorCode", BASE_ENUM)) :]
        ok, msgs = run((1, 6), body)
        self.assertTrue(ok, msgs)
        # ...and it does need the MINOR bump.
        ok, msgs = run((1, 5), body)
        self.assertFalse(ok)
        self.assertIn("at least a MINOR bump", msgs[-1])

    def test_appending_a_case_to_an_enum_with_fields_is_minor(self):
        body = BASE[: 2 + len(flat_enum("ErrorCode", BASE_ENUM))] + data_enum("Action", ["startOver", "playAgain", "markWatched"])
        ok, msgs = run((1, 6), body)
        self.assertTrue(ok, msgs)

    def test_inserting_a_code_in_the_middle_and_renumbering_needs_major(self):
        # What CORE-060 did to 1.5: a new code in the middle moved the ones after it.
        moved = numbered("badServerAddress", "authCookieRefused", "storeFailed", "authLocked")
        body = BASE[:2] + flat_enum("ErrorCode", moved) + data_enum("Action", ["startOver", "playAgain"])
        ok, msgs = run((1, 6), body)
        self.assertFalse(ok)
        self.assertIn("removed or renumbered, so CORE_ABI needs a MAJOR bump", msgs[-1])
        self.assertIn("  ! ErrorCode.storeFailed changed wire number from 2 to 3", msgs)
        self.assertIn("  ! ErrorCode.storeFailed changed raw value from 2 to 3", msgs)
        ok, msgs = run((2, 0), body)
        self.assertTrue(ok, msgs)

    def test_reordering_an_enum_with_fields_needs_major(self):
        body = BASE[: 2 + len(flat_enum("ErrorCode", BASE_ENUM))] + data_enum("Action", ["playAgain", "startOver"])
        ok, msgs = run((1, 6), body)
        self.assertFalse(ok)
        self.assertIn("  ! Action.startOver changed wire number from 1 to 2", msgs)

    def test_removing_a_case_needs_major(self):
        body = BASE[:2] + flat_enum("ErrorCode", BASE_ENUM[:2]) + data_enum("Action", ["startOver", "playAgain"])
        ok, msgs = run((1, 6), body)
        self.assertFalse(ok)
        self.assertIn("  ! ErrorCode.authLocked (number 3) was removed", msgs)
        ok, msgs = run((2, 0), body)
        self.assertTrue(ok, msgs)

    def test_a_number_that_is_not_the_place_fails_without_a_base(self):
        # A new code put in the middle with a fresh number: the raw value says 4, the wire 2.
        body = BASE[:2] + flat_enum("ErrorCode", [("badServerAddress", 1), ("authForbidden", 4), ("storeFailed", 2), ("authLocked", 3)])
        ok, msgs = abi.evaluate((9, 0), body, None)
        self.assertFalse(ok)
        self.assertTrue(any("ErrorCode.authForbidden is number 4 but goes on the wire as 2" in m for m in msgs), msgs)

    def test_a_plain_enum_without_numbers_fails(self):
        body = BASE[:2] + flat_enum("Severity", numbered("info", "warn"), raw=False)
        ok, msgs = abi.evaluate((9, 0), body, None)
        self.assertFalse(ok)
        self.assertTrue(any("enum Severity has plain names but no explicit numbers" in m for m in msgs), msgs)

    def test_an_enum_with_fields_needs_no_numbers(self):
        ok, msgs = abi.evaluate((1, 5), BASE, None)
        self.assertTrue(ok, msgs)

    def test_the_committed_snapshot_follows_the_rule(self):
        _, body = abi.parse_snapshot(abi.SNAPSHOT.read_text())
        enums = abi.Enums(body)
        self.assertEqual(abi.rule_problems(enums), [])
        # The parser really found the enums, so the pass above means something.
        self.assertGreater(len(enums.wire["ErrorCode"]), 80)
        self.assertEqual(enums.raw["ErrorCode"], enums.wire["ErrorCode"])
        self.assertIn("Action", enums.wire)


import sys  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
import publish_adapters  # noqa: E402

SWIFT = """\
/**
 * A doc.
 */
public protocol PlayerEngine: AnyObject, Sendable {
    func capabilities()  -> PlayerEngineCaps

    func stop() throws
}
open class PlayerEngineImpl: PlayerEngine {
    func x() { }
}
public struct PlayerEngineCaps: Equatable {
    public var engineId: String
    public init(engineId: String) {
        self.engineId = engineId
    }
}
public struct Unrelated {
}
"""


class PublishAdapters(unittest.TestCase):
    """CORE-127: the excerpts in core/bindings/adapters."""

    def test_takes_each_declaration_with_its_doc_and_nothing_else(self):
        out = publish_adapters.blocks(SWIFT, publish_adapters.SWIFT_DECL, ["PlayerEngine", "PlayerEngineCaps"])
        self.assertTrue(out.startswith("/**\n * A doc.\n */\npublic protocol PlayerEngine"), out)
        self.assertIn("    func stop() throws\n}\n\npublic struct PlayerEngineCaps", out)
        self.assertTrue(out.endswith("        self.engineId = engineId\n    }\n}\n"), out)
        self.assertNotIn("Impl", out)
        self.assertNotIn("Unrelated", out)

    def test_a_missing_declaration_stops_it(self):
        with self.assertRaises(SystemExit):
            publish_adapters.blocks(SWIFT, publish_adapters.SWIFT_DECL, ["DisplayCaps"])

    def test_kotlin_calls_errors_exceptions(self):
        self.assertEqual(publish_adapters.kotlin_name("AdapterError"), "AdapterException")
        self.assertEqual(publish_adapters.kotlin_name("FactName"), "FactName")


if __name__ == "__main__":
    unittest.main(verbosity=2)
