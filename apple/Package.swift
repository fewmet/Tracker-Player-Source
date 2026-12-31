// swift-tools-version: 6.0
import PackageDescription

// For building the iPhone app from Windows with xtool; the Mac app and the test builds use project.yml.
let package = Package(
    name: "TrackerPlayer",
    platforms: [.iOS(.v18), .macOS(.v15)],
    products: [.library(name: "TrackerPlayer", targets: ["TrackerPlayer"])],
    dependencies: [.package(path: "Core")],
    targets: [.target(name: "TrackerPlayer", dependencies: ["Core"], path: "App", swiftSettings: [.swiftLanguageMode(.v5)])]
)
