// swift-tools-version:5.9
// Link with the engine's library, and say where it is when the program starts:
//   swift run -Xlinker -L../lib/macos-arm64 -Xlinker -rpath -Xlinker "$PWD/../lib/macos-arm64" example FILE.pdf
// In Xcode, add libpdfrender.a for the device or the simulator to the app and link it.
import PackageDescription

let package = Package(
    name: "BloodPDF",
    platforms: [.macOS("15.0"), .iOS("17.0"), .macCatalyst("17.0"), .tvOS("17.0"), .visionOS("1.0")],
    products: [.library(name: "BloodPDF", targets: ["BloodPDF"])],
    targets: [
        .target(name: "CBloodPDF"),
        .target(name: "BloodPDF", dependencies: ["CBloodPDF"], linkerSettings: [.linkedLibrary("pdfrender")]),
        .executableTarget(name: "example", dependencies: ["BloodPDF"]),
    ]
)
