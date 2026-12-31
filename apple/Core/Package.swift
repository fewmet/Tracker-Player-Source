// swift-tools-version: 6.0
import PackageDescription

// The site's rules without any screen, so they can be checked on any computer.
let package = Package(
    name: "Core",
    platforms: [.iOS(.v18), .macOS(.v15)],
    products: [.library(name: "Core", targets: ["Core", "Master"])],
    targets: [.target(name: "Core"), .target(name: "Master", cSettings: [.unsafeFlags(["-O2"])]), .testTarget(name: "CoreTests", dependencies: ["Core", "Master"])],
    swiftLanguageModes: [.v5]
)
