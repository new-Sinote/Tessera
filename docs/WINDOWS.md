# Windows — Tessera platform notes

**Status:** Windows 11 `verified` (daily driver + live launches);
Windows 10 22H2 `not implemented` (F6 blocked — needs a Win10
machine). Every claim below names its evidence.

## Verified on Windows 11

- Sandbox bundle launches, GPU default path works, clean exit
  (`verified`, repeated live runs).
- Kill-on-close job reaps CEF helpers on force-kill (S3, live).
- DLL search-order hardening active; unexpected-DLL scan reports
  (and allowlists the real bundled set) at startup (S1).
- Workstation-lock watcher thread spawns; vault lock state machine
  tested (S2 `partial` — live lock event needs a human to lock).
- Profile ACL refusal path exists (S2 `partial` — live test needs
  a world-writable dir + human judgement of the notice).

## Not yet verified

- Windows 10 22H2 (F6) — blocked, needs hardware/OS.
- IME composition, 150%/200% scaling, multi-monitor, snap layouts
  (F6) — blocked, needs hardware + human.
- Narrator/NVDA smoke (F5) — blocked, needs a human.
- Windows Hello consent prompts (S4) — blocked, needs a human.
