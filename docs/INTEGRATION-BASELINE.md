# Integration baseline: saved plates, offline

The six bundled models reproduced the [headless comparison](FIRST-WORKFLOW.md#headless-comparison).
The normal desktop pin **does not** identify this engine. This is a local
source baseline, not a release, desktop test or print approval.

## Which sources?

| Build input | Git base | SHA-256 of the complete input list |
|---|---|---|
| [HFW through DECISION-58](baseline/hfw.sha256) | `a8d314b935e2d6aa8279917149d5b478a97b4cab` | `5fd27bbcde46d0ac7ca4e80ead934f018667457ac149b2626282f4c96f0f2421` |
| [NextLayer-rust through D229](baseline/nextlayer.sha256) | `4a760c3f7c844eeeb139ee8a86856a3b85aa9a6b` | `421e76c5d102d19cc7d9165d033d46433bce1719d958bce75d0043b1203f447d` |

The lists are allowlists, grouped by Git status at capture. Each row
identifies the file's **working copy bytes**, including both workspace
manifests and locks, the unmodified Voron profile and the six STL hashes.
Use `sha256sum docs/baseline/*.sha256` from HFW to identify the lists.
A Git checkout alone is insufficient. Keep the actual source copies:
hashes cannot restore uncommitted work.

Inventory before adding this record (`git rev-parse HEAD` and
`git status --short --untracked-files=all` in each root; nothing staged):

- **HFW:** 52 modified, 29 new. The list includes the whole crate tree:
  24 modified and 21 new files, including the split engine, writer,
  bridge, 3MF and overhang modules and regression tests. Tests are
  retained for review, not executed by this release build. Outside this
  comparison: AGENTS and README, 19 modified and three new documents,
  the corpus jobs, two generators, four modified and five new scripts.
  Keep this work too: the engine gate needs the new 3MF and job-report
  checks. Benchmarks and coupon preparation are not replay steps.
- **NextLayer-rust:** four modified, seven new. Include the inherited-width
  fix and tests in `crates/nextlayer-hfw/src/slice.rs`, the new
  `crates/nextlayer-hfw/examples/compare_plate.rs` and `tools/compare-hfw`.
  Only core and the adapter are needed from the workspace. Three documentation
  changes and five local screenshots stay out. No desktop assets, preset
  store, private models, prior builds or previous jobs are copied.

## Replay

Use the two matching source directories and an already populated offline
Cargo cache (including the pinned Git dependency). Tested on x86_64 Linux
with rustc and Cargo 1.100.1 and Python 3.14.10 (`rustc -vV`, `cargo -V`,
`python3 --version`; Python needs `tomllib`). From HFW in Fish:

```fish
mkdir -p target
set evidence (mktemp -d target/integration.XXXXXXXX); or return
set run $evidence/replay
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=3 systemd-run --user --scope -q \
    -p MemoryMax=6G -p MemorySwapMax=2G -- \
    python3 -u scripts/check-integration.py ../NextLayer-rust $run \
    > $evidence/replay.log 2>&1; or return
cat $evidence/replay.log
set expected (realpath docs/baseline/outputs.sha256)
pushd $run/results; or return
sha256sum -c $expected
popd
```

The [checker](../scripts/check-integration.py) refuses a reused directory
and checks every listed input before compiling. It needs no Git metadata.
To replay after the working trees move on, use the same checker and lists
with `--hfw $previous/HFW $previous/NextLayer-rust $run` instead of
`../NextLayer-rust $run`, where `$previous` is a preserved successful run.
Use a fresh destination. Never update the expected hashes to clear a mismatch.

D229's build and comparison functions run directly on the copies. The CLI
uses `cargo build --frozen --release -p hfw-cli`; the temporary adapter builds
offline against the same HFW sources using a copy of the app lock and local
Cargo patches. Both checkouts keep their pins and locks. The dependency
graphs differ: the CLI uses i_overlay 9.2.0 and the adapter 9.2.1
(`grep -A1 '^name = "i_overlay"$' Cargo.lock $run/results/Cargo.lock`).
The [expected results](baseline/outputs.sha256) include the
resolved scratch lock as well as one G-code hash per fixture, taken from
the earlier DECISION-58 run, not learned from the rebuild.

## What passed

Each of two fresh builds started with empty target directories. The second
used only a separate source copy, the checker and its lists, not either live
checkout. In each build **all 30 exports verified and matched the recorded
bytes**; no fixture skipped and no adapter warnings. The inputs were cube,
thin wall, taper wall, sphere, bridge and island in hole.

- The adapter sliced with four threads, saved a fresh native project,
  reopened it with the same profile and checked placement, object settings,
  warnings, preview toolpaths and exported bytes.
- The CLI replayed the extracted `plate-1.3mf` with one thread and no
  `--place`. Both loose STL controls (one and four threads) also matched
  for each of these fixtures. The checker requires all five exports to
  match the recorded hash, not just each other.
- Each `results/<fixture>/` contains the native and inner projects,
  G-code and individual `--check-gcode` reports. Keep the replay log:
  it identifies the toolchain, binaries, inputs, placements and warnings.
  Binary hashes can differ between builds; the reproducibility check is
  on the source lists, dependency resolution and verified G-code.

### Build identity and limits

SHA-256 from the [original comparison command](FIRST-WORKFLOW.md#headless-comparison)
and the second clean replay log above:

| Run | hfw-cli | compare-plate |
|---|---|---|
| Original | `0901a941d1ddd371fdc03b013a1b0798e3154296ee3200375137173809f961da` | `28c63791b9a2213d436a641c8a5cee25a373234a4eafa8bcbc2bccb3d52bbfb7` |
| Isolated replay | `7c713cec3ca15b3ef25b1072a33fc4c8426de921ac843c10aed6fee6f1207b8c` | `187f596f88efdd6de99b193ebbfe7e2f3b28c0bc182a34cc5d1b1b62ac6e3b4c` |

As a cross-check, rebuilding at the original source paths with fresh
targets reproduced the original adapter binary, but the CLI still had
the clean replay hash. Use `cargo build --frozen --release -p hfw-cli`
and, separately, `cargo build --frozen --release --manifest-path PATH`
on a copy of the original scratch manifest and lock, each with its own
new `--target-dir`; compare with `sha256sum`. The earlier run logged Git
status, not complete source digests. The lists identify the reproduced
inputs; they cannot retroactively prove every historical source byte or
explain the CLI binary difference.

The separate HFW gate is `CARGO_NET_OFFLINE=true fish scripts/test-hfw.fish`.
Its 13 ignored tests are not missing fixture comparisons. They are in
the engine cabin, closing and wall-turn suites, kernel offsets and wall
field beads (inspect `ignored` in `cargo nextest list --workspace --all-targets --release --message-format json`).

This does not repeat the extended private-model run, exercise the desktop
or its preset restoration, run an external slicer or qualify a printer.
See [desktop acceptance](FIRST-WORKFLOW.md#desktop-acceptance-still-open)
before drawing conclusions about what the user sees.
