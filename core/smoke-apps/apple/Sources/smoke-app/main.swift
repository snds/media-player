// The Swift smoke-test app (CORE-092). Prints the scenario's lines, one per check.
// Usage: smoke-app [fixtures folder, default scripts/smoke]
import SmokeKit

let fixtures = CommandLine.arguments.dropFirst().first ?? "scripts/smoke"
for line in try await runSmokeScenario(fixtures: fixtures) {
    print(line)
}
