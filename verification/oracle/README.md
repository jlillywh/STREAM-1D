# Linked HEC-RAS oracle

Compare STREAM-1D to output from **bundled HEC-RAS project files** (`.g01` + plan + flow). Same geometry source as the mapped STREAM inputs — not hand-waved golden numbers.

Requires `maturin develop --features python`. HEC-RAS is optional (committed references are used by default).

## Run

```bash
# Default: ConSpan steady culvert
bash verification/oracle/run_oracle.sh

# All linked-verify checks that need no HEC-RAS install
python3 verification/oracle/scripts/run_oracle_ci.py
```

Covers the ConSpan culvert profiles and two open-channel reaches (`python/test_hecras_open_channel.py`).

The unsteady references are used by `python/test_unsteady.py` (ConSpan plan 08) and `python/test_hecras_open_channel.py`. `compare_unsteady_project.py` compares any solved HEC-RAS 1D unsteady project.

## Scenarios

| Scenario | Project | What it checks |
|----------|---------|----------------|
| `conspan_steady_linked.json` | `projects/conspan/` | Steady profiles vs CSV export |

Scenario manifests live in `scenarios/`. Reference WSEL JSON/CSV paths are listed in each manifest under `reference.file`.

## Refresh HEC-RAS reference (Windows)

```powershell
$env:HECRAS_RAS_EXE = 'C:\Program Files (x86)\HEC\HEC-RAS\7.0.1\Ras.exe'
python verification/oracle/scripts/run_ras_reference.py `
  --scenario verification/oracle/scenarios/conspan_steady_linked.json
```

Then commit the updated reference JSON under `projects/<name>/`. Verify without RAS:

```bash
python3 verification/oracle/scripts/run_ras_reference.py \
  --scenario verification/oracle/scenarios/conspan_steady_linked.json \
  --skip-ras-run --verify
```

Optional: `pip install -r verification/requirements-oracle-hecras.txt` (ras-commander, h5py).

## Layout

```text
run_linked_verify.py    CLI
run_oracle.sh           wrapper
lib/                    parsers, mappers, compare
projects/               bundled .g01 + plan + flow + reference JSON
scenarios/              linked scenario JSON
cases/                  experimental JSON→HEC emitter (see cases/README.md)
```

## Related

- Frozen JSON goldens: [`../README.md`](../README.md)
- HEC-RAS scope and known deltas: [`../../docs/reference/hecras_parity.md`](../../docs/reference/hecras_parity.md)
