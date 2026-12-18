# HFW development roadmap

Build an independent Rust engine that people can rely on through NextLayer-rust.
Start with a narrow, documented set of single-material FFF workflows. Grow it
as repeatable results justify it. Other slicers are useful comparisons, not
dependencies or a checklist we must finish before anyone can use our work.

[Current evidence](STATUS.md) · [Reliability checks and limits](RELIABILITY.md) · [Previous plan](archive/ROADMAP-pre-reliability.md)

## Now — verify the same job through the desktop

**Next task, in NextLayer-rust:** use the [identified engine and adapter](INTEGRATION-BASELINE.md)
for the [desktop acceptance checks](FIRST-WORKFLOW.md#desktop-acceptance-still-open).
First establish which engine the desktop actually links. The existing pin
alone does not include the tested changes. Stop if the build or profile
cannot be matched. Commits and pin changes require separate approval.

**Baseline established locally:** clean builds from the recorded inputs
reproduced the [headless comparison](FIRST-WORKFLOW.md#headless-comparison)
on the bundled fixtures. The manifests identify uncommitted files, not
a published revision. Preserve both trees and the independent source copy.

**Completed in software:** [R1–R10](RELIABILITY.md) and the follow-up
[gap-strand](BUGS.md#corner-contact-could-erase-a-whole-gap-fill-strand),
[bridge overlap](BUGS.md#solid-and-internal-bridge-overlap) and
[skin turn](BUGS.md#skin-turns-along-an-internal-bridge) regressions.
The local adapter, reopen and CLI replay agree on the tested plates.
This does not qualify the desktop or a physical printer.

For each change: show the failing case, make the smallest coherent repair,
check the actual output and nearby unaffected cases, compare thread counts
and run `fish scripts/test-hfw.fish`. Read the output including skipped checks.
Record the result and remaining uncertainty. A failed check is not fixed by
relaxing the test. Keep one investigation active at a time.

## Prove useful parts through the slicer

Compare the desktop export with the CLI replay of the saved plate, with
the bundled profile unchanged. Explain differences before physical testing.
Application integration and its own verification belong in NextLayer-rust.

For approved physical comparisons use the [print protocol](PRINT-TESTS.md).
Start with fit and wall-to-top contact. Then check a roof over sparse fill,
overhangs, separated islands and an everyday functional part at realistic
speeds. Add a support removal test before claiming support quality.
Define acceptance before printing; record failures as well as successes.

**Reopen deeper planning work only with evidence.** An actual repeatable
roof defect may justify planning infill and bridges together. Visible travel
scars may justify broader ordering work. Neither a difference in total plastic
nor a theoretical missed contact alone justifies another tuning campaign.

## First public testing milestone

Resolve the outstanding provenance question in [the provenance log](PROVENANCE.md)
and DECISION-6 before distribution. Invite testers when someone outside development can:

- Install or build a named NextLayer-rust and HFW combination from documented
  instructions, without private files or local machine paths.
- Choose a documented printer, material and process combination, see limits
  and warnings, inspect the preview and reproduce an example export.
- Check a small set of useful parts against published observations, dimensions
  and known limitations. No unresolved invalid-output defect in that scope.
- Report a failure with a shareable reproducer and return to a known working
  version. Publish build identifiers, changes, licence information and a
  reporting route alongside the test release.

This is a testing milestone, not a claim of universal compatibility. Broaden
profiles, hardware and features after each supported workflow is dependable.
Multi-material, new file formats and feature-count targets do not take priority
over these checks. Publication and printer operation require separate approval.


