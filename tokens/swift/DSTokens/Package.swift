// swift-tools-version: 6.0
// Hand-written. Sources/DSTokens/DSTokens.swift is generated from tokens/src.
// Minimum OS versions are the spike's working values, awaiting the Apple surface plan's final numbers.
import PackageDescription

let package = Package(
    name: "DSTokens",
    platforms: [.iOS(.v17), .tvOS(.v17), .macOS(.v14)],
    products: [.library(name: "DSTokens", targets: ["DSTokens"])],
    targets: [
        .target(name: "DSTokens"),
        .testTarget(name: "DSTokensTests", dependencies: ["DSTokens"]),
    ]
)
