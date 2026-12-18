#!/usr/bin/env fish
# Optional live comparisons after building target/release/hfw-cli.

function fail --argument-names message
    printf 'Benchmark failed: %s\n' "$message" >&2
    exit 1
end

cd (dirname (status filename))/..; or fail 'cannot enter the project root'
test -x target/release/hfw-cli; or fail 'build hfw-cli with cargo build --release -p hfw-cli first'
for tool in prusa-slicer orca-slicer
    command -q $tool; or fail "missing tool: $tool"
end

printf '\n== Two-reference oracle ==\n'
set -l fixtures fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl \
    fixtures/cone.stl fixtures/bridge30.stl fixtures/overhang.stl \
    fixtures/overhang_span.stl fixtures/overhang_tall.stl \
    fixtures/stress_gear.stl fixtures/taper_wall.stl fixtures/thin_wall.stl
set -l report (python3 scripts/oracle.py $fixtures)
set -l result $status
printf '%s\n' $report
set -l one_ref (string match -- '*one reference: no spread*' $report)
printf '  %d of %d fixtures are one-way (a reference refused the shape)\n' (count $one_ref) (count $fixtures)
test $result -eq 0; or fail 'fixture panel'

set -l benchy ~/downloads/3DBenchy.stl
if test -f "$benchy"
    python3 scripts/oracle.py "$benchy"; or fail 'Benchy comparison'
else
    printf '  skipped the Benchy: %s is not on this machine.\n' "$benchy"
end

python3 scripts/oracle.py fixtures/cube.stl fixtures/sphere.stl fixtures/torus.stl --plate
or fail 'plate comparison'
python3 scripts/oracle.py fixtures/overhang_tall.stl --support
or fail 'support comparison'

printf '\n== Corpus against live slicers and recorded baseline ==\n'
python3 scripts/corpus.py --check; or fail 'live corpus comparison'

printf '\nHFW SLICER BENCHMARKS PASSED.\n'
