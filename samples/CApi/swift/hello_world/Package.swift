// swift-tools-version:5.9
// The Swift hello world of FerroUI: main.swift and the bindings of its selection (ferroui.json),
// written by scripts/generate_swift_bindings.py into ferroui/.
import PackageDescription

let package = Package(
    name: "hello_world",
    targets: [
        .executableTarget(name: "hello_world", path: ".", exclude: ["ferroui.json"],
                          sources: ["main.swift", "ferroui/FerroUI.swift"]),
    ]
)
