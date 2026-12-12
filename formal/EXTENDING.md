# Extending FerroLean to New FerroUI Subsystems

Adding formal verification for a new FerroUI subsystem (e.g., animations, text layout, docking, data grid virtualization, compositor dirty rects) takes 4 steps:

1. **Create a Lean 4 module** under `formal/FerroLean/<Subsystem>/<Module>.lean` importing `FerroLean.Core.Types`, and re-export it from `formal/FerroLean.lean`.
   - Write executable Lean functions mirroring the production Rust logic so they can be both proved AND queried by `ferroui-oracle`.
   - Prove theorems using kernel tactics (`omega`, `decide`, `simp`, `induction`, `cases`) — never `sorry` or custom axioms.
2. **Register each theorem** in `formal/FerroLean/Registry.lean` (`allLaws`) with its exact `sourceFile` and `sourceLines` anchor.
3. **Bind production constants** in `formal/contracts.json` so `check_contracts.py` catches source drift automatically.
4. **Expose an oracle command** in `formal/Oracle.lean`, add a vector in `formal/tools/verify.py`, and add a Rust differential test calling `ferroui-oracle` in the corresponding crate.

Then run:

```bash
python3 formal/tools/verify.py --all --write-laws
```
