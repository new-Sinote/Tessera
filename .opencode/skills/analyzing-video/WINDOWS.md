# Windows notes for this skill (installed 2026-12-18)

Upstream skill: https://github.com/bsisduck/video-analyzer-skill (`analyzing-video`).
The scripts are bash; on this Windows machine run them with Git Bash, not PowerShell:

- Bash is not on the PowerShell PATH. Use the full path:
  `C:\Program Files\Git\bin\bash.exe`
- `python3` in Git Bash resolves to the broken Microsoft Store stub
  (`...\WindowsApps\python3`). Prepend this folder's shim directory to PATH so
  `python3` points at the real Python 3.12 install:
  `export PATH="/c/New folder/.opencode/skills/analyzing-video/scripts/win-shims:$PATH"`
- Paths with spaces (`C:\New folder\...`) must stay quoted inside bash scripts;
  passing them through PowerShell `bash -c '...'` mangles quoting — use a runner `.sh` file instead.
- `ffmpeg`/`ffprobe`: present via WinGet (`C:\Users\Me\AppData\Local\Microsoft\WinGet\Links\`), visible to Git Bash.
- `bc`: listed in upstream SKILL.md prerequisites but **not actually used** by any script (verified by grep, 2026-12-18).
- `whisper` CLI: not installed. Auto-transcription mode needs it:
  `python -m pip install openai-whisper` (real python: `C:\Users\Me\AppData\Local\Programs\Python\Python312\python.exe`).
  Visual-only mode ("skip audio") and user-provided transcripts work without it.

Verified: `scripts/video-info.sh` smoke-tested under Git Bash against a generated
640x360/3s test clip — correct JSON output (tier short, stream 0).
