# HFW documentation

**[Start here](START-HERE.md) → [Current evidence](STATUS.md) → [Development order](ROADMAP.md)**

Use the roadmap for priorities, not the last paragraph of a test log. Historical
results apply to the build and settings recorded there.

## Printing and testing

| Question | Read |
|---|---|
| How does a slicer turn a shape into paths? | [The engine explained](EXPLAINED.md) |
| What failed, and how can it be checked? | [Reliability checks and limits](RELIABILITY.md) · [Defects and regressions](BUGS.md) |
| What is the first test workflow? | [Offline cube, headless results and remaining desktop checks](FIRST-WORKFLOW.md) |
| Which engine and adapter produced the saved-plate results? | [Integration baseline and clean offline replay](INTEGRATION-BASELINE.md) |
| How do I exercise the CLI? | [Build and usage](../README.md) · [Manual software checks](TESTING-BY-HAND.md) |
| How do we judge a physical comparison? | [Test protocol](PRINT-TESTS.md) · [Print observations and corrections](real-prints.md) |
| How do other slicers behave on the same fixtures? | [Measurement log](ORACLE.md) · [Dated capability checks](ENGINE-PARITY.md) |

## Engineering reference

| Topic | Documents |
|---|---|
| Architecture | [Design](../DESIGN.md) · [Stage behaviour](BEHAVIOR-NOTES.md) · [Decisions and reversals](DECISIONS.md) |
| NextLayer integration | [Application boundary and legacy ABI](NEXTLAYER-BRIDGE.md) · [Preview contract and historical renderer choices](PREVIEW-RENDERER.md) |
| Geometry and planning | [Wall and skin widths](WIDTH-MODEL.md) · [Support design](SUPPORTS.md) · [Painting](PAINT.md) · [Text](TEXT.md) |
| Settings across NextLayer, HFW, OrcaSlicer and PrusaSlicer | [Master inventory and review list](SETTINGS-INVENTORY.md) · [All names, filterable](settings-inventory.tsv) |
| Profiles | [Preset intake](PRESETS.md) · [Generated settings ledger](SETTINGS-LEDGER.md) · [Generated gaps](SETTINGS-GAPS.md) · [Generated capability backlog](PARITY-BACKLOG.md) |
| Contributing | [Project rules](../AGENTS.md) · [Origins](../MIGRATION.md) · [Clean-room provenance](PROVENANCE.md) |

The generated inventories describe coverage, not print readiness. Change their
generators, not the tables. Follow the clean-room exclusions in the project
rules; excluded design material is intentionally not part of this reading path.

## Historical records

[Previous roadmap](archive/ROADMAP-pre-reliability.md) ·
[November audit](archive/AUDIT-2026-11.md) · [December audit](archive/AUDIT-2026-12.md) ·
[Offset brief](archive/OFFSET-BRIEF.md) · [Speed brief](archive/SLICE-SPEED-BRIEF.md) ·
[Speed measurements](archive/SLICE-SPEED-STATUS-2026-11-19.md)

## Keeping this useful

- Change [status](STATUS.md) when the evidence changes. Name the build and
  replay command for software measurements; name the run and method for prints.
- Change the [roadmap](ROADMAP.md) when priorities change. Keep one current task.
- Track software scope and remaining proof in [reliability](RELIABILITY.md). Record a
  resolved defect and its reproducer in [bugs](BUGS.md), not a new competing plan.
- Keep observations intact. Append corrections, label obsolete instructions
  and link to evidence rather than copying scores across pages.
