// swift-tools-version:5.9
// CORE-092: the Swift smoke-test app. It uses the core the way an app does: it depends on
// the AppCore Swift package from scripts/package-apple.sh (or the `core-apple` CI artifact
// unzipped into core/target/apple) and runs the shared smoke scenario through it.
//
//   SmokeKit        the scenario, as a library (also compiled by the smoke scripts)
//   smoke-app       macOS command-line app: prints one line per check
//   SmokeKitTests   runs the scenario on macOS; builds (never runs) for iOS and tvOS simulators
//
// Run and build with scripts/smoke/smoke-apple-app.sh.
import PackageDescription

let package = Package(
    name: "SmokeApp",
    platforms: [.iOS("26.0"), .tvOS("26.0"), .macOS("26.0")],
    dependencies: [.package(path: "../../target/apple/AppCore")],
    targets: [
        .target(name: "SmokeKit", dependencies: [.product(name: "AppCore", package: "AppCore")]),
        .executableTarget(name: "smoke-app", dependencies: ["SmokeKit"]),
        .testTarget(name: "SmokeKitTests", dependencies: ["SmokeKit"]),
    ]
)
