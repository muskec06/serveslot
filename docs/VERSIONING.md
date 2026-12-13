# Versioning and compatibility

Serveslot has one version number for the runtime (`serveslotd`), the
embedding crate (`serveslot`) and the SDKs. It is set once, in the
workspace `Cargo.toml`. `serveslotd --version`, `serveslot_version()` and
`serveslot_sdk::version()` all report it; the C header has `SSP_VERSION`
and the Python module `__version__` (a test keeps them equal).

## Version numbers

Versions follow [Semantic Versioning](https://semver.org/). Before 1.0:

- `0.MINOR.0` may break any of the interfaces below; CHANGELOG.md says what
  breaks and how to move.
- `0.MINOR.PATCH` (PATCH > 0) only fixes bugs and keeps every interface.

From 1.0 a breaking change needs a new major version.

## Interfaces and their own version numbers

Some interfaces carry a number of their own, because the two sides are
built and upgraded separately.

| Interface | Number | Rule |
| --- | --- | --- |
| Plugin control protocol (Unix socket / named pipe) | `PROTOCOL_VERSION` (now 5); the runtime still serves `PROTOCOL_VERSION_MIN` (now 3): versions 3 and 4 read lossless topics as lossy ones | A plugin built against an older SDK keeps working for as long as its protocol version is ≥ the minimum. Raising the minimum is a breaking change. |
| Embedded C ABI (`serveslot.h`) | `SERVESLOT_ABI_VERSION` (now 1) | Applications check `serveslot_abi_version()` at start-up. A changed or removed function raises the number. |
| Manifest (`slot.toml`) | none | Unknown fields are errors. New optional fields may come in a minor version; a field changes meaning or is removed only in a breaking version. |
| Package format (`.slot`, docs/PACKAGE.md) | none | Packages made by an older `serveslotd pack` install on newer runtimes within the same major version; a layout change is a breaking change. |
| Shared-memory topic layout | `serveslot-proto::layout::LAYOUT_VERSION` (now 2) | Changes come with a new control protocol version, so old and new plugins never share a topic with different layouts. |

## Supported Rust version

The minimum supported Rust version (MSRV) is 1.85, in `rust-version` in the
workspace `Cargo.toml`. CI builds the shipped crates with it. It is the
first version that can read the manifests of our dependencies, which use
edition 2024. Raising the MSRV is allowed in a minor version and is noted
in CHANGELOG.md.

## Platforms

Tested on every change: Linux x86_64, macOS 15 on Apple Silicon (GitHub
Actions), and Windows Server 2025 x86_64 (GitHub Actions). Other targets
may build but are not tested.
