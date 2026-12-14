# Start here

Everything needed to understand this engine, the application it feeds, and how to work on either
with the coding agent. Written 2026-11-19; **rewritten 2026-12-09** so it describes the present
rather than layering corrections over the old plan. Where a number is measured, the command that
measures it is named.

## 1. Two programs, not one

**HFW is the engine.** `~/dev/HFW`. An STL or 3MF goes in, printable G-code comes out, and a
verifier re-reads the file and checks it. It has no window. About **73,500 lines of Rust across 17
crates** (`find crates -name '*.rs' | xargs wc -l | tail -1`).

**NextLayer-rust is the live application.** `~/dev/NextLayer-rust`. The window, the bed, the
settings panel, the layer slider, the 3D preview. It links HFW's **Rust API directly** — no
process, no C ABI on that path — and it is where all interface work happens.

**The Qt application is the frozen interface reference.** `~/dev/NextLayer`. It still runs and
still slices through `hfw-cli`; it is kept so screens and numbers can be compared against it. It is
not where work happens, and the phase plan that existed to delete its C++ engine is retired.

An engine and a car. The dashboard does not move the car; it points at the engine.

Two consequences worth holding onto:

- **A build of HFW takes a minute** (Rust, small). A **first build of the Qt application takes
  hours** (C++, on top of PrusaSlicer's dependency tree). Different projects, different costs.
- The application **cannot be better than the engine it runs**, and the engine cannot be judged
  from the application's screens alone.

## 2. Where things are

| path | what it is | who writes it | cost to rebuild |
|---|---|---|---|
| `~/dev/HFW` | the engine. This repository | us | ~1–2 minutes (`cargo`) |
| `~/dev/HFW/.venv` | Python used by `scripts/` for measurement and SVG checking | us | minutes, needs network |
| `~/dev/HFW/archive/` | the two prototypes the engine was merged from, session junk | nobody | n/a |
| `~/dev/NextLayer-rust` | the live application | us | minutes (`tools/nl-build`) |
| `~/dev/NextLayer` | the frozen Qt interface reference | nobody | hours with its dependency tree |
| `~/dev/layer` | printer control surface (Quickshell) | us | minutes |
| `~/dev/webb-shell` | the desktop shell (Quickshell) | us | minutes |

**Git.** Both engine and application are git repositories with GitHub remotes. HFW's remote is
public; the machine may be ahead of it, and **nothing is pushed without an explicit request**.

## 3. The words

- **build** — turn source into a runnable program.
- **cargo** — builds Rust. **cmake/ninja** — build C++.
- **dependency** — someone else's code the project needs.
- **`target/`** — HFW's build output. `cargo clean` deletes it; costs a minute. Never `cargo clean`
  without naming the project.
- **repo, commit, push** — a folder with history; a snapshot; an upload of snapshots.
- **working tree / uncommitted** — edits on disk not yet snapshotted.
- **STL / 3MF** — 3D model files. **G-code** — what the printer executes.
- **profile / preset** — printer, material and process settings in a text file. HFW has
  `profiles/voron_klipper.cfg` and `profiles/generic_marlin.cfg`; `--bundle` reads a whole vendor
  library.
- **gate** — the script that says whether the project is healthy, by running it and reading the
  output, never by assuming.
- **oracle** — another slicer run as a separate program to produce a number to compare against.
  PrusaSlicer and OrcaSlicer are oracles; libslic3r is never a dependency.

## 4. Running the engine

```fish
cd ~/dev/HFW
cargo build --release -p hfw-cli          # ~10 s incremental, ~1–2 min from clean

# printable G-code for the Voron, verified before it is trusted
./target/release/hfw-cli fixtures/cube.stl \
    --profile profiles/voron_klipper.cfg --gcode /tmp/cube.gcode

# re-check a file independently of the program that wrote it
./target/release/hfw-cli --check-gcode /tmp/cube.gcode --profile profiles/voron_klipper.cfg

# one layer as an SVG where the stroke width is the real bead width
./target/release/hfw-cli fixtures/stress_gear.stl --z 3 --no-infill --svg /tmp/gear.svg

# a plate: several STLs, or a 3MF whose build items carry their own placement
./target/release/hfw-cli a.stl b.stl project.3mf --profile profiles/voron_klipper.cfg --gcode plate.gcode

# a whole preset library: pick one machine, process and filament
./target/release/hfw-cli --bundle /opt/orca-slicer/resources/profiles --list-bundle

# every gate: fmt, clippy -D warnings, tests, release build, 88 end-to-end sections,
# the corpus, and the comparison against PrusaSlicer and OrcaSlicer when installed
fish scripts/test-hfw.fish               # ends: ALL HFW ENGINE CHECKS PASSED.
```

`TESTING-BY-HAND.md` is the long version of the above, with what each output means.
`EXPLAINED.md` says what the stages do and what the parity numbers mean.

## 5. Running the application

```fish
cd ~/dev/NextLayer-rust
tools/nl-build check|build|release|test|clippy|gate|run
tools/nl-cockpit start|cmd|state|shot|stop     # drives the running window over a text socket
```

Every heavy command there runs inside a memory-capped systemd scope (`MemoryMax=6G`), because this
machine has 16 GB and zram-only swap, and an uncapped build has frozen the desktop before. One
build at a time: concurrent runs share `/tmp` paths and can report failures that do not exist.

The application resolves the engine through HFW's Rust crate; the Qt reference resolves `hfw-cli`
in this order and refuses to slice if none exists (no fallback, by design):

1. `NEXT_LAYER_HFW`, if set;
2. `hfw-cli` in `../libexec/next-layer/` beside the binary;
3. `hfw-cli` on `PATH`;
4. `/home/cwebb/dev/HFW/target/release/hfw-cli` (the development path).

## 6. Where the work stands

- **This repository**: `STATUS.md` (numbers), `EXPLAINED.md` (plain words), `ROADMAP.md` (order),
  `BUGS.md` (defects and their repros).
- **The application**: `~/dev/NextLayer-rust/docs/STATE.md` → "The next piece of work".

The engine is a working one-extruder slicer: walls and sparse infill match the references within
their own disagreement on the simple shapes, solid skin now shares the wall's groove overlap (the
2026-12-14 deck-gap fix), and multi-material, STEP import and snug/organic supports are not built.
The next step is to judge the Benchy print that was running at 2026-12-14 18:46 UTC
(`~/print-test/benchy-width2.gcode`, which already carries the deck and seam fixes and the dry
profile), then run the gate and record the verdict (`ROADMAP.md` §1, `docs/real-prints.md`).

## 7. The documents

`docs/README.md` says what each one is for. The short version:

| read | for |
|---|---|
| `STATUS.md` | where it stands, with a command behind every number |
| `EXPLAINED.md` | the pipeline and the parity numbers, without jargon |
| `ROADMAP.md` | the order of work and why |
| `ENGINE-PARITY.md` | the capability checklist, each item with its check |
| `BUGS.md` | one defect per entry: symptom, cause, fix, repro |
| `DECISIONS.md` | every choice the code cannot explain, and how to reverse it |
| `SETTINGS-LEDGER.md` / `SETTINGS-GAPS.md` | every setting, applied or not (generated) |
| `ORACLE.md` | the measured comparison against the two references |
| `NEXTLAYER-BRIDGE.md` | how the application hands a job to the engine |

## 8. Working on this with the coding agent

- **The gate is the contract.** Report a result as *ran and passed*, *ran what could be run*, or
  *cannot run here* — never infer from an exit code alone.
- **A number in a document names the command that produced it.** If it cannot be re-measured, it
  does not belong.
- **Generated documents are generated**: the ledger, the gaps, the backlog and
  `crates/config/assets/settings-surface.json` come from `tools/gen-settings-*.py`. Edit the tool,
  never the output.
- **Clean-room.** Never write code by reading Slic3r/PrusaSlicer/OrcaSlicer/CuraEngine/libArachne
  source. Behaviour is learned by measuring those tools through `scripts/oracle.py`, and every
  module records what it was built from in `PROVENANCE.md`.
- **Memory** is `~/.pi/agent/projects-memory/HFW/MEMORY.md`: read it at the start of a session,
  write findings at the moment of discovery, dead ends first.
