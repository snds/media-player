# Surface adapter interfaces (contract v0)

What the core needs from each device, as interfaces your app implements. The contract and its rules are [engineering/core/05-surface-adapter-contract.md](../../../engineering/core/05-surface-adapter-contract.md); §1.1 there says how v0 differs from its sketches and which calls are reserved.

- `swift/CoreAdapters.swift`: the Swift protocols and their types.
- `kotlin/CoreAdapters.kt`: the Kotlin interfaces and their types (package `uniffi.core_api`).
- `ts/adapters.ts`: the TypeScript interfaces, with every type file they use. This folder type-checks on its own.

Everything here is generated from `core_adapters!` in `core/bindings/api/src/adapters.rs`. Don't edit it. To refresh it after changing the contract:

```sh
core/scripts/generate-bindings.sh && core/scripts/abi-check.py write core/generated/swift
```

The Swift and Kotlin files are excerpts for reading. An app builds against the whole generated module. CI fails when this folder is out of date.

Each adapter has a fake and a contract suite in `core/sim/src/adapters/`; a real adapter must pass its suite.
