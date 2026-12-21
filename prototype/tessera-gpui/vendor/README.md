# vendor/ — resolution stub

`gpui-platform-web/` is a dependency-free stub crate (empty `lib.rs`,
features `default`/`multithreaded`) patched in via `[patch.crates-io]`
in this crate's `Cargo.toml`.

Why it exists: `gpui_platform_web` (wasm-only, pulled into resolution
by gpui-kit's `gpui-pre` feature) pins `unicode-properties =0.1.3`,
while `tessera-browser`'s transitive deps need `^0.1.5`. Cargo must
unify same-bucket 0.1.x ranges and disjoint ranges cannot unify, so
resolution fails without the patch. The stub is never compiled for
the Windows target (wasm-only crate); it exists only so the resolver
can unify.

Do not delete it. Remove only when gpui-kit drops the `gpui-pre`
dependency or the unicode-properties pins converge.
