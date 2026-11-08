// Runs the scenario through the AppCore package on macOS. CI also builds this target for
// the iOS and tvOS simulators (build only, no simulator is started), so every simulator
// slice links into a test bundle. The exact lines are compared across bindings in CI.
import Foundation
import SmokeKit
import XCTest

final class ScenarioTests: XCTestCase {
    func testScenarioRunsThroughThePackage() async throws {
        // core/smoke-apps/apple/Tests/SmokeKitTests/ScenarioTests.swift -> core/scripts/smoke
        let core = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let lines = try await runSmokeScenario(fixtures: core.appendingPathComponent("scripts/smoke").path)
        XCTAssertEqual(lines.count, 15, lines.joined(separator: "\n"))
        XCTAssertTrue(lines[0].hasPrefix("abi="), lines[0])
        XCTAssertFalse(lines.contains { $0.contains("wrong screen") })
        XCTAssertTrue(lines.last?.hasPrefix("restored lines=") == true, lines.last ?? "")
    }
}
