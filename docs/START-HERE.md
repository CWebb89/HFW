# Start here: from a model to a printed part

We are building our own desktop slicer, **NextLayer-rust**, and our own slicing
engine, **HFW**. Success means someone can open a model, choose a supported
profile, inspect the result, print a useful part and repeat it without needing
the developer beside them.

**[What works today](STATUS.md) · [What we're doing next](ROADMAP.md) · [All documents](README.md)**

## Where a problem belongs

| What happens | Responsible project |
|---|---|
| You arrange parts, choose a material and change a setting. | NextLayer-rust owns the window and controls. |
| The plate, transforms and resolved settings become a slicing job. | The app calls HFW's Rust API directly. HFW owns the plate and engine contracts. |
| Each layer gets walls, fill, supports, travels and extrusion commands. | HFW plans and writes the file. |
| You inspect a layer or export the job. | HFW provides the move plan and verification result. NextLayer-rust presents them. |
| Plastic goes down. | The printer, material, environment and file all matter. Record what happened before assigning a cause. |

A missing control and a control that changes nothing are different bugs.
Trace the setting from the app to HFW and then to the actual moves before
deciding where to fix it. The CLI is a diagnostic tool, not how the live
app slices. The earlier Qt application is a frozen reference.

## How we know something works

A **fixture** is a model kept unchanged so we can repeat a check. A **profile**
describes the printer, material and process. A **regression test** catches a
specific failure if it comes back. The **gate** runs the project's software checks.

For example, a top surface can use the right total amount of plastic and still
have a gap along the wall. We need to check where the lines end, inspect what
the app exports and look at the printed edge. Each answers a different question.

- [Plain-language engine guide](EXPLAINED.md) explains layers, paths and comparisons.
- [Build and inspect](../README.md#build-and-check) and [manual checks](TESTING-BY-HAND.md) are for developers.
- [Print record](real-prints.md) contains observations, including failures.
  Old files and historical test instructions are not a print queue.

## Who does what

The maintainer chooses engineering order, investigates causes, writes tests
and reports what changed in ordinary printing terms. The person printing can
contribute a model, a photo, measurements or a description of what they expected.
They do not need to diagnose the algorithm. Ask for a product preference when
there is a real trade-off, and get explicit approval before printer access,
physical tests or publication. A roadmap is not permission to operate hardware.

For a useful report include the app and engine versions, a shareable model or
minimal reproduction, the profile changes, expected and actual results, and
the affected layer or side. Remove private paths, printer addresses, credentials
and identifying metadata before sharing. Do not post unreviewed printer jobs.
