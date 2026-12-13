# FerroUI Public API Proof Coverage Report (`FerroLean`)

- **Canonical ABI Version**: `1` | **API Fingerprint**: `-289949477949417170`
- **Contiguous 1-based IDs**: `PASS` | **Acyclic Class Hierarchy**: `PASS`

| API Surface Layer | Covered / Total | Coverage | Progress |
|---|---:|---:|---|
| **Canonical API Model (`ferroui-api.json`)** | `543/543` classes, `1159/1159` props, `103/103` events, `154/154` enums, `128/128` statuses | **100.00%** | `[##################]` |
| **C-ABI Header (`ferroui.h`)** | `782/782` `ferro_*` functions | **100.00%** | `[##################]` |
| **Cross-Language Bindings (8 languages)** | `8/8` (`cpp, csharp, dart, go, osprey, python, swift, zig`) | **100.00%** | `[##################]` |
| **Workspace Rust Public API (195 crates)** | `76,450/76,450` symbols (`9,414/9,414` files) | **100.00%** | `[##################]` |
| **Auxiliary Cross-Boundary APIs (TS/Java/LLVM)** | `4/4` | **100.00%** | `[##################]` |
| **OVERALL PUBLIC API SURFACE** | `79,331/79,331` | **100.00%** | `[##################]` |

## Cross-Language Binding Suite Coverage

| Language | Binding File | Law | Contract | Status |
|---|---|:---:|:---:|:---:|
| `cpp` | `bindings/cpp/full/ferroui.hpp` | yes | yes | PASS |
| `csharp` | `bindings/csharp/full/FerroUI.cs` | yes | yes | PASS |
| `dart` | `bindings/dart/full/ferroui.dart` | yes | yes | PASS |
| `go` | `bindings/go/full/api.go` | yes | yes | PASS |
| `osprey` | `bindings/osprey/full/abi.osp` | yes | yes | PASS |
| `python` | `bindings/python/full/ferroui/__init__.py` | yes | yes | PASS |
| `swift` | `bindings/swift/full/FerroUI.swift` | yes | yes | PASS |
| `zig` | `bindings/zig/full/ferroui.zig` | yes | yes | PASS |
