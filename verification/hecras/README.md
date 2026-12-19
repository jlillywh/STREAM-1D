# HEC-RAS 7.0.2 Runner (`verification/hecras/`)

Reusable WSL2 -> Windows HEC-RAS 7.0.2 command-line runner, COM bridge/weir dumper, and steady-profile HDF reader.

## Prerequisites

- WSL2 Linux with Windows HEC-RAS 7.0.2 installed at `C:\Program Files (x86)\HEC\HEC-RAS\7.0.2\Ras.exe`.
- Windows temp work folder: `C:\Users\jason\AppData\Local\Temp\stream1d_hecras` (`/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras`).
- Python 3 (stdlib for `copy`, `run`, `bridges`; `h5py` required for `xs` — available in `/tmp/claude-1000/s/143946279310/scratchpad/venv/bin/python`).

## Layout

- `run_hecras.py` — main CLI entry point; deploys `ps1/*.ps1` to the work folder before PowerShell calls.
- `ps1/run2.ps1` — runs `Ras.exe -c "<prj>" "<plan>"` hidden and waits up to timeout.
- `ps1/rascom.ps1` — C# reflection helper (`RasCom.Call`) for COM methods with `ByRef` array parameters (`Output_GetNodes`).
- `ps1/bridges.ps1` — dumps COM `Output_NodeOutput` variables at every bridge (`BR`) node for `updn` 0 and 1.
- `ps1/now.ps1` — returns current Windows UTC `.NET` ticks for process-start tracking.
- `ps1/cleanup.ps1` — stops (by PID) only `Ras`, `RasPlotDriver`, and `RasSteady` processes started after a given UTC tick timestamp.

## Usage

```bash
PY=/tmp/claude-1000/s/143946279310/scratchpad/venv/bin/python

# 1. Copy an entire HEC-RAS project folder into the work folder
$PY verification/hecras/run_hecras.py copy /path/to/project my_copy

# 2. Prune PROJECT.prj to a single plan, run HEC-RAS, and clean up own processes
$PY verification/hecras/run_hecras.py run my_copy Baxter.prj p01

# 3. Dump COM bridge/weir variables to CSV (missing 3.4E+38 values become empty cells)
$PY verification/hecras/run_hecras.py bridges my_copy Baxter.prj "Baxter River" "Upper Reach,Lower Reach" 12 -o out.csv

# 4. Print WS/EG/Q per cross section and profile from a plan HDF
$PY verification/hecras/run_hecras.py xs my_copy Baxter.p01.hdf
```

### COM Variable IDs

| ID | Meaning |
|----|---------|
| 2 | Water Surface (WS) |
| 3 | Energy Grade (EG) |
| 9 | Total Flow (Q) |
| 94 | Weir Flow (Q Weir) |
| 95 | Weir Flow Area |
| 96 | Weir Station Left |
| 97 | Weir Station Right |
| 98 | Weir Max Depth |
| 99 | Weir Avg Depth |
| 100 | Weir Submergence |
| 102 | Weir Top Width |
| 132 | Bridge Flow (Q Bridge) |

## Hard Rules (Desktop Safety)

Violating these rules can corrupt user files or pop blocking dialogs on the Windows desktop:

1. **Never modify anything under `/mnt/c/Users/jason/OneDrive`.** Work only on copies inside `/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras`.
2. **Copy ALL files of a project folder when copying.** Missing companion files make HEC-RAS pop a blocking dialog.
3. **Prune `.prj` to the single target plan.** `Ras.exe -c` runs every plan listed in the `.prj`; delete every `Plan File=` line except the one being run.
4. **Restrict COM `Output_NodeOutput` calls.** Only query `updn` `0` or `1` at bridge (`BR`) nodes whose indexes were returned by `Output_GetNodes`; invalid node/updn arguments pop an error dialog on the desktop.
5. **Wrap every `powershell.exe` call in `timeout` (<= 600 s)** and run from `/mnt/c/Users/jason`.
6. **Clean up only your own processes.** Record the Windows start time before a run and afterwards stop (by PID) only `Ras`, `RasPlotDriver`, and `RasSteady` processes whose `StartTime` is after it. Never kill all `Ras*` processes.
7. **Do not touch port 8000, git config, `cargo fmt`, or commit.**
