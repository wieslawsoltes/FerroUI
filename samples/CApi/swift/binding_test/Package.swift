// swift-tools-version:5.9
// The tests of the Swift bindings: main.swift over the full bindings (bindings/swift/full).
import PackageDescription

let package = Package(
    name: "binding_test",
    targets: [
        .executableTarget(name: "binding_test", path: "../../../..",
                          sources: ["samples/CApi/swift/binding_test/main.swift", "bindings/swift/full/FerroUI.swift"]),
    ]
)
