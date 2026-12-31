# RsiCraft v0.5.0

## What is new

- New: `rsicraft optimize` improves a function you bring. It records your code as the baseline, searches, then checks the result on held-out cases; `--out` writes the best program.
- New: `rsicraft holdout` scores the baseline and the best program again on cases the search never saw. `rsicraft evaluate --code-file` scores a program from a file.
- New: `tasks/pack-v3`, three tasks with room above a first answer: job-shop scheduling, a 400-point tour and circle packing.
- Changed: experience memory and the adaptive schedule are off by default, because neither beat the plain search in our measurements. `RSICRAFT_MEMORY=on` and `RSICRAFT_SCHEDULE=adaptive` switch them on.
- Fixed: The programs start on a Windows without the Visual C++ runtime. Before, they needed `VCRUNTIME140.dll` and did not start on a fresh Windows.
- Fixed: No black console window beside the app, and none flashes up when a candidate program runs.

## Downloads (Windows x64)

- `rsicraft-0.5.0-setup.exe`: installer for your user account, no admin rights needed.
- `rsicraft-app.exe`: the desktop window.
- `rsicraft.exe`: command line and MCP server.
- `rsicraft-v0.5.0.mcpb`: extension for Claude Desktop.
- `SHA256SUMS.txt`: checksums.

The files are not code-signed. If Windows SmartScreen warns, choose More info > Run anyway.

## What this is

A local evolutionary code search tool. A local model writes a program for a task you define with a scoring script, runs it, and keeps drafting, repairing, improving and recombining candidates.

It is not recursive self-improvement. No model has been trained by RSICraft; the training path exists as code and has never been run. See `docs/OPENRSI_PARITY_AUDIT.md`.

## You need

- Windows x64 and a local model server: Ollama, LM Studio or llama-server.
- Python 3 for the local sandbox, or Docker for the isolated one. The local sandbox runs model-written code with your user rights.
