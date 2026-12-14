# Known warnings: markup, build task, view and generated code

Part of the warning-free builds (#2052, #2046). This file lists the warnings of the markup crates
(`ferroui-markup`, `ferroui-markup-xaml`, `ferroui-markup-xaml-loader`,
`ferroui-markup-xaml-winui`), the build task (`ferroui-build`, `ferroui-build-scan`), the view
crate (`ferroui-view`, `ferroui-view-macros`) and the code they generate that are left in the code
because a fix could affect performance. The CI gate of #2051 reads it as the list of known
exceptions.

## Performance-sensitive warnings left in the code

None at present.

## Fixes on run-time paths that change no generated machine code

These warnings were on or near run-time paths and were fixed, because the fix leaves the code a
release build runs unchanged:

| Warning | Fix | Why it is neutral |
|---|---|---|
| `ferroui-markup-xaml`, `data/dynamic_resource_expression.rs`: `DynamicResourceExpression::new` never used | under `#[cfg(test)]` | Only the tests call it; the extension calls `with_held_anchor`, which is unchanged. |
| `ferroui-markup-xaml`, `populate_overrides.rs`: fields `key` and `previous` of `PopulateOverrideGuard` never read; `RefCell` and `HashMap` unused | under `cfg(any(feature = "runtime-populate", test))` | A guard is made only by `scoped_populate_override`, under the same `cfg`; with the feature the type is unchanged, without it no guard exists. |
| `ferroui-markup-xaml-loader`, `runtime/type_system/runtime_type_system.rs`: `is_definition_field` never used | removed | A private function nothing called. |
| Generated loader table of a class file (`rust_emitter/compiled.rs`): `uri` unused | named `_uri` when the table has no entry | A parameter name; the function and its callers are unchanged. |
| Generated crate file (`ferroui-build`, `compiled_markup`): `register` and its items never used in a crate that does not call `register` | `#[allow(dead_code)]` on `register`, stated in the generator | An attribute; the code is unchanged. |
