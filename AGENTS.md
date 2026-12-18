# HFW

The Rust slicing engine: mesh in, verified G-code out. Start with
`docs/START-HERE.md` for orientation and `docs/ROADMAP.md` for priorities.

`~/dev/NextLayer-rust` is the live application: it links this engine's **Rust API
directly** (no process, no C ABI on that path). The frozen Qt application
`~/dev/NextLayer` still slices through `hfw-cli` and the C ABI, and is the interface
reference. The application is the grader: nothing here is "done" because it compiles.

## Layout

- `crates/` — the engine. `mesh` (parse, weld, repair), `font` (TrueType
  outlines), `text` (outlines as extrude-ready prisms), `geometry` (integer
  nanometre points, exact predicates), `kernel` (float regions, indices, offsets),
  `slicing`, `walls`, `infill`, `support`, `toolpath`, `gcode` (writer and
  independent verifier), `engine` (the pipeline), `plate` (the document, project files,
  arrange), `config` (presets, the settings surface), `capi` (the C ABI for the Qt
  application), `cli` (`hfw-cli`), `skeleton` (skeletal beads, used by the wall stage
  for the middle-bead case).
- `fixtures/` — the test models. Numbers in the documents are measured on these.
- `profiles/` — `voron_klipper.cfg`, `generic_marlin.cfg`.
- `scripts/` — the gate (`test-hfw.fish`), benchmarks, oracle and defect-mesh
  generators. Run by `fish`; Python runs from `.venv/bin/python`.
- `tools/` — ledger and gap generators. Their output is generated; edit the tool.
- `docs/` — see `docs/README.md` for which document answers what.
- `reference/` — third-party reference material, never a source of code.
- `archive/` — the two prototypes this engine was merged from, plus old agent
  session output. Nothing in it is read by the build or the gate.

## Hard rules

- **The gate is the contract.** `fish scripts/test-hfw.fish` must end
  `ALL HFW ENGINE CHECKS PASSED.` It runs fmt, Clippy with `-D warnings`, the
  tests, the release build and end-to-end checks against the real binary.
  A change that has not run it is not finished.
- **Determinism is a feature.** The same input must produce byte-identical
  G-code, single-threaded and multi-threaded (`HFW_THREADS`). A change that
  breaks it is a defect, not a tradeoff.
- **Clean-room.** Never write code by reading Slic3r, PrusaSlicer, OrcaSlicer,
  CuraEngine or libArachne source. Behaviour is learned by measuring those tools
  through `scripts/oracle.py`, and every module records what it was built from in
  `docs/PROVENANCE.md`. A new crate or a new algorithm gets a row there in the
  same commit.
  The rule covers what a model is *shown*, not only what a person reads: never
  paste their source into a session, never ask a model to translate or reproduce
  it, and never ask for "code like Arachne" — a model can return memorised
  fragments without either side noticing. Ask for the *published method* instead,
  and name it in the brief:
  - the peer-reviewed paper: Kuipers, Doubrovski, Wu and Wang, *A framework for
    adaptive width control of dense contour-parallel toolpaths in FDM*,
    Computer-Aided Design 128 (2020) 102907, open at `arXiv:2004.13497` —
    formulas and pseudocode, no C++;
  - the vendor's user-facing documentation and the release notes that say what a
    knob does;
  - the tools' behaviour, measured by `scripts/oracle.py`;
  - the preset and dialect files this engine already parses.
  Not legal inputs: anything under `reference/` or `~/dev/reference/`, and the
  derived structure recorded in `docs/WALLS-SKELETON.md` and `crates/skeleton`
  (DECISION-6) — hand those to a model and the derivative structure comes back
  with them. `extensions/guards.ts` now refuses the mechanical half: writing
  into an AGPL tree, copying out of one, and a source file carrying that
  project's identifiers or copyright header.
- **Generated documents are generated.** `docs/SETTINGS-LEDGER.md`,
  `docs/SETTINGS-GAPS.md`, `docs/PARITY-BACKLOG.md` and
  `crates/config/assets/settings-surface.json` come from `tools/gen-settings-*.py`.
  Edit the tool and re-run it; never hand-edit the output.
- **Fixtures are inputs to recorded numbers.** Changing one invalidates every
  figure quoted against it; re-measure in the same commit or do not change it.
- **A number in a document names the command that produced it.** If it cannot be
  re-measured, it does not belong in the document.
- **Keep dependencies minimal.** Direct dependencies include `i_overlay` in
  `kernel`, `zip` in `mesh` and `regex` in `gcode`. Check the current manifests
  with `cargo tree --offline --workspace --depth 1 --no-dedupe`. Name and justify any new
  dependency before editing a manifest; don't add one for a small local helper.
- **Never delete `~/dev/next-layer/upstream/build`** and never `cargo clean`
  without saying which project — here it costs a minute, there it costs hours.
- **Do not add work to the application from here.** An interface change the
  application needs is a next-layer change; `docs/NEXTLAYER-BRIDGE.md` records how
  the two sides currently talk.

## Verifying a change

```fish
fish scripts/test-hfw.fish                     # everything
cargo test --release --workspace               # tests only
cargo clippy --release --workspace -- -D warnings
HFW_PY=.venv/bin/python fish scripts/wallbench.fish    # wall coverage and speed
.venv/bin/python scripts/oracle.py fixtures/cube.stl   # against Prusa/Orca
```

The Tests section of the gate prefers `cargo nextest` when it is installed: process-per-test,
and `--no-fail-fast` means one run lists every failing test instead of stopping at the first.
nextest never runs doctests, so the gate follows it with `cargo test --doc --workspace
--release`; without nextest the section is the plain `cargo test --workspace --all-targets
--release` it has always been.

Report in one of three forms and no other: **ran and passed**, **ran what could
be run** (what ran, what did not, why), or **cannot run here** (the command and
what is missing). Timing claims are the median of at least three runs.

## Language server (pi)

pi has no LSP of its own; `@gitawego/pi-lsp` is installed and runs `rust-analyzer` over a
persistent per-project session, configured by `~/.pi/agent/pi-lsp.json`. Use it *before*
grepping when the question is about types rather than text — `lsp_definition`, `lsp_references`,
`lsp_hover`, `lsp_symbols`, `lsp_workspace_symbol`, `lsp_call_hierarchy`, `lsp_rename` (preview
only, never `apply`) — and `lsp_diagnostics` for one file instead of a whole-workspace clippy
when only one file changed.

- A position is a **0-based line/character at a usage site** — the tools do not take a symbol
name. Absolute and relative paths both work; the **first call of a session may answer `file not
found`** while rust-analyzer is still loading — retry it (or pass `wait: "full"` to
`lsp_diagnostics`) before concluding a path form is wrong.
- Its diagnostics are `cargo check` of the touched package (`check.workspace = false`), not
clippy, and not this repository's lint set. Feedback, never the verdict: the gate decides.
- The first call after a session start pays the workspace load (~40 s measured on these 17
crates); warm `cargo clippy --release --workspace -- -D warnings` is 21 s here, so the LSP is
for questions the compiler output does not answer, not for replacing it.

## Where the truth is

- Memory store: `~/.pi/agent/projects-memory/HFW/MEMORY.md` — decisions, measured
  facts, dead ends. Read it at the start of a session, write to it at the moment
  something is learned.
- `docs/STATUS.md` — what works, with numbers.
- `docs/ROADMAP.md` — what is next and why that order.
- `docs/DECISIONS.md` — why it is built this way, and how each choice reverses.
- `docs/RELIABILITY.md` — software fixes, scope and unproven claims.
- `docs/FIRST-WORKFLOW.md` — adapter evidence and desktop acceptance checks.
- `docs/ENGINE-PARITY.md` — historical capability checks, not a work order.
- `docs/SETTINGS-LEDGER.md` — the settings inventory, generated.

## Conventions

- Documentation comments on public items (the workspace warns on `missing_docs`);
  no inline comments — if a line needs one, rename or restructure it.
- No stubs, no TODOs, no placeholder implementations. Finish it or say why not.
- Scripts a user runs are Fish. The agent's own shell is POSIX sh; do not paste
  Fish into it.
- Tests live beside what they test; a fix that changes an output adds the case
  that would have caught it.
