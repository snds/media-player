import SwiftUI
import XCTest
@testable import DSTokens

/// Compares every token in every allowed mode with generated/table.json, the table the generator read.
/// Reflection means a new token is checked with no change to this file.
final class GeneratedValuesTests: XCTestCase {
    private func loadTable() throws -> [String: Any] {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("generated/table.json")
        return try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
    }

    private func points(_ d: [String: Any]) -> Double {
        let value = d["value"] as! Double
        return d["unit"] as! String == "rem" ? value * 16 : value
    }

    private func check(_ actual: Any, _ type: String, _ e: Any, _ label: String) {
        let tolerance = 0.002
        switch type {
        case "color":
            let c = e as! [String: Any]
            let r = (actual as! Color).resolve(in: EnvironmentValues())
            XCTAssertEqual(Double(r.red), c["r"] as! Double / 255, accuracy: tolerance, label)
            XCTAssertEqual(Double(r.green), c["g"] as! Double / 255, accuracy: tolerance, label)
            XCTAssertEqual(Double(r.blue), c["b"] as! Double / 255, accuracy: tolerance, label)
            XCTAssertEqual(Double(r.opacity), c["a"] as! Double, accuracy: tolerance, label)
        case "dimension":
            XCTAssertEqual(Double(actual as! CGFloat), points(e as! [String: Any]), accuracy: tolerance, label)
        case "duration":
            XCTAssertEqual(actual as! TimeInterval, e as! Double / 1000, accuracy: tolerance, label)
        case "number":
            XCTAssertEqual(actual as! Double, e as! Double, accuracy: tolerance, label)
        case "cubicBezier":
            let b = e as! [Double]
            XCTAssertEqual(actual as! DSCurve, DSCurve(x1: b[0], y1: b[1], x2: b[2], y2: b[3]), label)
        case "transition":
            let t = e as! [String: Any], a = actual as! DSTransition
            XCTAssertEqual(a.duration, t["durationMs"] as! Double / 1000, accuracy: tolerance, label)
            XCTAssertEqual(a.delay, t["delayMs"] as! Double / 1000, accuracy: tolerance, label)
            check(a.curve, "cubicBezier", t["easing"]!, label)
            _ = a.animation
        case "typography":
            let t = e as! [String: Any], a = actual as! DSTypography
            XCTAssertEqual(Double(a.size), points(t["fontSize"] as! [String: Any]), accuracy: tolerance, label)
            XCTAssertEqual(a.weight, t["fontWeight"] as! Int, label)
            XCTAssertEqual(a.lineHeightMultiple, t["lineHeight"] as! Double, accuracy: tolerance, label)
            XCTAssertEqual(Double(a.letterSpacing), points(t["letterSpacing"] as! [String: Any]), accuracy: tolerance, label)
            XCTAssertEqual(a.family, .system, label)
            _ = a.font
        default:
            XCTFail("\(label): the test doesn't know type \(type)")
        }
    }

    func testEveryTokenInEveryModeMatchesTheTable() throws {
        let table = try loadTable()
        let tokens = try XCTUnwrap(table["tokens"] as? [[String: Any]])
        let modes = try XCTUnwrap(table["modes"] as? [[String: String]])
        var checks = 0
        for mode in modes {
            let t = DSTokens(
                form: try XCTUnwrap(DSForm(rawValue: mode["form"]!)),
                theme: try XCTUnwrap(DSTheme(rawValue: mode["theme"]!)),
                motion: try XCTUnwrap(DSMotion(rawValue: mode["motion"]!))
            )
            let fields = Dictionary(uniqueKeysWithValues: Mirror(reflecting: t).children.map { ($0.label!, $0.value) })
            XCTAssertEqual(fields.count, tokens.count, "The struct and the table list different tokens")
            let key = "\(mode["form"]!)|\(mode["theme"]!)|\(mode["motion"]!)"
            for token in tokens {
                let name = token["name"] as! String
                let values = token["values"] as! [String: Any]
                check(try XCTUnwrap(fields[name], name), token["type"] as! String, values[key]!, "\(name) in \(key)")
                checks += 1
            }
        }
        XCTAssertGreaterThan(checks, 0)
        print("Checked \(checks) token values against generated/table.json")
    }

    func testLightOnTVFallsBackToDark() {
        XCTAssertEqual(
            DSTokens(form: .tv, theme: .light).colorSurfaceBase.resolve(in: EnvironmentValues()),
            DSTokens(form: .tv, theme: .dark).colorSurfaceBase.resolve(in: EnvironmentValues())
        )
    }
}
