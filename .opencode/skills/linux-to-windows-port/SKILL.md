---
name: linux-to-windows-port
description: Port Linux/POSIX applications and daemons to native Windows binaries using Win32, Winsock2, WGC/D3D11, WASAPI, Media Foundation, and DXGI. Use when mapping POSIX APIs, handling Windows paths, permissions, file locking, or process management, preserving TACT/CASC or Lightforge protocol logic, or verifying Windows build and runtime parity.
---

# Linux-to-Windows Porting

Port Linux/POSIX software to native Windows without rewriting working, platform-neutral core logic.

## Core rules

- **Native APIs first.** Prefer Win32, Winsock2, Named Pipes, WGC/D3D11, WASAPI, Media Foundation, and DXGI over emulation or POSIX compatibility layers unless the user asks otherwise.
- **Separate core from platform code.** Keep protocol, storage, and distribution logic platform-neutral; put OS-specific behavior in adapters behind `#[cfg(windows)]` / `#ifdef _WIN32`. Prefer Rust abstractions and existing cross-platform dependencies, and adapt existing code rather than rewriting it.
- **Keep Linux working.** Preserve the original Linux build and behavior unless the user explicitly asks to replace it.
- **Licensing is an explicit project decision.** Check the license of the code being ported and of every dependency; never automatically reject GPL or other copyleft code. Lightforge is GPL-3.0, so porting its actual code requires respecting GPL-3.0 obligations (licensing the combined work under GPL-3.0 and providing corresponding source as required). Follow the project's stated license policy; flag conflicts before mixing code. If no policy is stated, confirm the intended policy with the user before porting or adding code.
- **No security bypasses.** Never bypass authentication, account security, or access controls.
- **Be explicit about gaps.** Document unsupported services, features lacking Windows parity, and anything not verified on a real Windows host or CI runner.

## Workflow

1. **Inventory POSIX surfaces.** Search for `fork`/`exec`, Unix sockets, `epoll`/`inotify`, `/proc`/`/sys`, `dlopen`, X11/Wayland, `pthread`, signals, PTY/TTY handling, shell assumptions, `/etc` or `~/.config` paths, and Unix permission assumptions.
2. **Map replacements.**

| POSIX / Linux surface | Native Windows replacement |
|---|---|
| Sockets / IPC | Winsock2, Named Pipes, or loopback TCP |
| Threads / synchronization | `std::thread`, SRWLOCK, Win32 events, condition variables |
| Paths / environment | `std::filesystem` + `KNOWNFOLDERID`; resolve known folders; never hardcode `/etc` or `~/.config` |
| Media / capture | Media Foundation, WASAPI, DXGI Desktop Duplication, or WGC |
| Process launch / management | Native Win32 APIs (`CreateProcess`, job objects, proper handle cleanup) |
| File watching | `ReadDirectoryChangesW` / overlapped I/O instead of `inotify` |

3. **Port incrementally.** Put adapters behind compile-time gates, keep the Linux build compiling, and identify platform-dependent assumptions before modifying each component.
4. **Verify on Windows.** Run the build, unit tests, and a smoke check for handle leaks, memory leaks, missing DLLs, and runtime failures; benchmark memory/CPU where required. Test on a real Windows environment and state what remains unverified.

## Lightforge-specific requirements

Apply these when porting Lightforge or a similar Blizzard game tool.

### Preserve working core logic

- Do not rewrite working TACT/NGDP protocol implementations, CASC storage, manifest parsing, download verification, or patching logic without demonstrated technical necessity.
- Isolate platform-dependent assumptions inside those components; never replace a working protocol implementation with an approximation.

### Windows game management

- Use native Windows process management and game launching.
- Handle Windows filesystem semantics correctly: case sensitivity, long paths, file locking, ACLs/DACLs, and permissions. Never assume Linux filesystem behavior applies.
- Resolve and respect Blizzard game installation directories.
- Implement safe installation, updating, repair, and verification workflows.

### Blizzard compatibility

- Research Blizzard's actual distribution protocols and service interfaces before implementing behavior.
- Do not assume Linux-specific workarounds are required on Windows.
- Preserve compatibility with existing Blizzard game manifests and CASC data.
- Never bypass authentication, account security, or access controls; document unsupported services and features rather than claiming they work.

### Performance

- Prioritize low idle RAM and CPU usage; avoid unnecessary background processes and polling.
- Use bounded caches and download buffers; do not load entire game manifests or archives into memory unnecessarily.
- Benchmark memory during idle, installation, patching, and game launching.

### Parity verification

- Compare Windows behavior against the original Lightforge implementation.
- Verify TACT downloads, CASC access, installation, patching, and integrity checks on a real Windows environment.
- Document every feature that cannot yet achieve parity.

## Done checklist

- [ ] Windows build, unit tests, and smoke check pass on a real Windows host; leaks and missing DLLs are checked.
- [ ] Linux build still compiles unless the user asked to replace it.
- [ ] License obligations for ported code and dependencies fit the project's policy.
- [ ] Swapped APIs and behavioral differences are documented.
- [ ] Unverified paths and parity gaps are listed.
- [ ] Lightforge: TACT downloads, CASC access, installation, patching, integrity checks, and game launching verified.

## Output format

When reporting port work, include:

- Every swapped syscall/API and why it changed.
- Behavioral differences to watch: case sensitivity, line endings, permissions/DACLs, long paths, file locking, locale, and path separators.
- License obligations for ported code and dependencies, and any conflict with the project's policy.
- Unverified paths that require a real Windows host or CI runner.
- For Lightforge: which of TACT downloads, CASC access, installation, patching, integrity checks, game launching, and parity checks were verified, and which gaps remain.
