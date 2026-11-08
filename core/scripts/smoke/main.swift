// Prints the shared smoke scenario's lines, one per check. The scenario itself lives in the
// Swift smoke app (core/smoke-apps/apple/Sources/SmokeKit/Scenario.swift), so the scripts and
// the app run the same checks; smoke.ts and the Kotlin app's Scenario.kt are its twins.
for line in try await runSmokeScenario(fixtures: "scripts/smoke") {
    print(line)
}
