# rsicraft 0.4.0 - preliminary release (2026-12-01)

**What this is:** a local evolutionary code search tool. A local model writes a program for a task you define with a scoring script, runs it, and keeps drafting, repairing, improving and recombining candidates. Desktop studio, CLI and MCP server in one install. It is modelled on the search half of Frontis-MA1 / OpenMLE (arXiv:2607.28568).

**What this is not:** recursive self-improvement. No model has been trained by rsicraft; the training path exists as code and has never been run. See `docs/OPENRSI_PARITY_AUDIT.md` for the comparison with the released OpenRSI code.

This is the first release with downloads. Earlier releases carried only the brochure.

## Downloads

- `rsicraft-0.4.0-setup.exe`: per-user installer (studio, CLI, Start Menu shortcut). The simplest way in.
- `rsicraft-app.exe`, `rsicraft.exe`: the studio and the CLI / MCP server as plain executables.
- `rsicraft-v0.4.0.mcpb`: Claude Desktop extension bundle.
- `rsicraft-0.4.0-windows-x64-portable.zip`: the same executables for the craft launcher. An extra, not the main download.
- `SHA256SUMS.txt`.

The executables are not code-signed, so Windows SmartScreen will ask before the first start.

## You need

- Windows x64 and a local model server: Ollama, LM Studio or llama-server. On an RTX 4090, `qwen3.8:27b` on Ollama runs a search step in about 8 seconds.
- Python 3 for the local sandbox (the newest uv-managed CPython is used when present), or Docker for the isolated one. The local sandbox runs model-written code as you.

## Changed since 0.3.1

- Searches run. Thinking is off by default (`reasoning_effort: none`); before, a reasoning model spent its whole completion budget thinking and campaigns stopped with zero steps.
- Operator prompts aim at the task's own score and show each parent's result. Share of children that beat their parent on pack-v2: 7 of 34 before, 16 of 31 after.
- Experience memory: every operator is shown what was tried around its parent, with scores and failure reasons.
- The campaign schedule follows the search: three drafts, a repair chain after a failure, then fresh drafts, crossovers and improvements by draw. `RSICRAFT_SCHEDULE=cycle` keeps the old fixed cycle.
- Held-out check (`scripts/bench-holdout.ps1`): re-scores the first and the best program of a run on instances the search never saw.
- The local sandbox uses the newest Python, not the oldest.
- Classified model-server errors with a fix for each, a provider preflight, undo and redo of the store, a ten-tab built-in manual.

## Measured, and how much

- With `qwen3.8:27b` on three pack-v2 tasks, search improves on the model's first working program by a few percent: median 1.04 in search, 1.06 on held-out instances, best beats first held out in 5 of 6 runs. Small, and real.
- Added after release (2026-12-01, afternoon): experience memory and the new schedule were measured against the old fixed cycle on all five pack-v2 tasks, 16 steps, 3 trials, scored on held-out instances. In 29 of 30 runs the program the search ends with beats the first working one on unseen instances. Memory and schedule made **no measurable difference** to where the search ends: both arms reach the same plateau on every task. The test tasks are too easy to tell search variants apart. Details: `docs/OPENRSI_PARITY_AUDIT.md`, section 6.
- Known weakness: after a failed repair, the next DEBUG step often repeats the same fix.
