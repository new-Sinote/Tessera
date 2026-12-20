# Licensing

**Date:** 2026-12-18. Licenses below are as reported by the GitHub API, the
local crate manifest, or the cloned project's `Cargo.toml`; the exact LICENSE
text was not read for every project. **NOASSERTION / none means treat as
all-rights-reserved until a human reads the LICENSE file.**

## Verified permissive (safe to depend on / copy small parts with notices)

| Project | License | Notes |
|---|---|---|
| `cef` crate (tauri-apps/cef-rs) | **Apache-2.0 OR MIT** | Verified in the local registry manifest. Dual `LICENSE-APACHE`/`LICENSE-MIT` in the repo. |
| rusqlite | MIT | Verified in cloned `Cargo.toml` 0.44.0. |
| chromiumoxide | Apache-2.0 | API-reported. |
| rustenium | MIT | API-reported. |
| downloadcraft | MIT | Verified in cloned `Cargo.toml`. |
| tabripple-desktop | Apache-2.0 | API-reported. |
| browser-window | MIT | API-reported. |
| arbalete | MPL-2.0 | Archived. |
| dive-browser | MIT | API-reported. |
| native-devtools-mcp | MIT | API-reported. |
| cargo-packager | Apache-2.0 | API-reported. |
| msixbundle-rs | MIT | API-reported. |
| crash-handling | Apache-2.0 | API-reported. |
| rust-minidump | MIT | API-reported. |
| passkey-rs | Apache-2.0 | API-reported. |
| keyring-rs / windows-native-keyring-store | Apache-2.0 | API-reported. |
| quinn | Apache-2.0 | API-reported. |
| h3 | MIT | API-reported. |
| tokio-tungstenite | MIT | API-reported. |
| web-extensions / web-extensions-sys | MIT | API-reported. |
| tela-zen | Apache-2.0 | API-reported. |
| octoweb | Apache-2.0 | API-reported. |
| puffin | Apache-2.0 | API-reported. |
| Jatwaa/oya-browser | Apache-2.0 (+ MIT files) | API-reported; confirm per file. |

Obligations: keep copyright and license notices; Apache-2.0 also requires
stating significant changes. These are compatible with a proprietary app.

## Copyleft - read before use

| Project | License | Obligation / risk |
|---|---|---|
| brave/adblock-rust | **MPL-2.0** | File-level copyleft. Linking the unmodified crate is fine; modified files must be published. |
| magnetite-browser/magnetite | **EUPL-1.2** | Copyleft; distribution of derivative works under EUPL may reach linked code. **Study patterns only; legal review before any code reuse.** |
| tielemans-dev/woven | **GPL-3.0** | Strong copyleft. Do not copy into Tessera; patterns/ideas only. |
| joshzcold/riptide | **GPL-3.0** | Same. |
| Novaturiente/nova-browser | **GPL-3.0** | Same. |
| chromiumembedded/cef | Other / NOASSERTION (BSD-style per project) | Exact SPDX **unverified**. CEF binaries bundle Chromium and third-party code; distribute CEF's license/notice files with the runtime. |
| stevepryde/thirtyfour | Other / NOASSERTION† | Exact terms unverified; read LICENSE. |
| hickory-dns | NOASSERTION† | Exact terms unverified; read LICENSE before use. |

## No clear license - study only, copy nothing

`ItMeCasey/IMC-Browse` (none), `cmdralph/Ferrite` (none),
`doktorigi/ferrite` (none), `saeedvaziry/polybrowser` (none),
`p5ihomode-dotcom/NovaBrowser` (none), `GR0SST/Echo` (NOASSERTION).

## Practical rules

1. Record source URL, commit, license and what was reused for every copied
   snippet in the research document that cites it.
2. Prefer depending on a crate over copying its code; MPL/Apache/MIT then keep
   their notices in the dependency tree.
3. Never copy EUPL/GPL code into the Tessera crate. Reimplement from the idea.
4. Keep a `THIRD_PARTY_NOTICES` file once dependencies are added; CEF runtime
   notices are required even for a portable build.
5. When a license is NOASSERTION or absent, assume no permission.
