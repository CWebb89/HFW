"""Exercise 3MF import limits with temporary copies of the cube project."""

from pathlib import Path
import subprocess
import sys
import tempfile
import warnings
import zipfile


def check(binary, directory):
    source = directory / "cube.3mf"
    output = directory / "cube.gcode"
    with zipfile.ZipFile("fixtures/cube-project.3mf") as fixture:
        parts = {name: fixture.read(name) for name in fixture.namelist()}

    def project(extra):
        used = sum(len(data) for name, data in parts.items() if name.startswith("Metadata/"))
        half = 16 * 1024 * 1024
        with zipfile.ZipFile(source, "w") as archive:
            for name, data in parts.items():
                archive.writestr(name, data)
            archive.writestr("Metadata/a.bin", bytes(half), zipfile.ZIP_DEFLATED)
            archive.writestr("Metadata/b.bin", bytes(half - used + extra), zipfile.ZIP_DEFLATED)

    def run(*flags):
        return subprocess.run(
            [binary, *flags, source, "--profile", "profiles/voron_klipper.cfg",
             "--gcode", output],
            capture_output=True, text=True, timeout=60,
        )

    def refused(reason, modes=((), ("--plate",))):
        for flags in modes:
            if flags:
                output.write_bytes(b"existing export")
            result = run(*flags)
            if result.returncode <= 0 or reason not in result.stderr:
                raise SystemExit(f"expected refusal ({reason}, {flags}), got {result}")
            if flags and output.read_bytes() != b"existing export":
                raise SystemExit("a failed import changed the existing export")
            if not flags and output.exists():
                raise SystemExit("a failed import left a partial export")
            output.unlink(missing_ok=True)

    project(0)
    result = run()
    if result.returncode or "verify RESULT PASS" not in result.stdout or not output.stat().st_size:
        raise SystemExit(f"at-limit project failed: {result}")
    output.unlink()
    original = source.read_bytes()
    project(1)
    refused("expanded metadata exceeds 32 MiB")
    name = "Metadata/Slic3r_PE_model.config"
    body = parts[name]
    source.write_bytes(original.replace(body, b"!" + body[1:], 1))
    refused(name)
    model = "3D/3dmodel.model"
    empty = '<object id="2"></object>'
    for child in range(2, 18):
        empty += (f'<object id="{child + 1}"><components>'
                  f'<component objectid="{child}"/><component objectid="{child}"/>'
                  '</components></object>')
    xml = parts[model].decode().replace("</resources>", empty + "</resources>")
    with zipfile.ZipFile(source, "w") as archive:
        archive.writestr(model, xml.replace("</build>", '<item objectid="18"/></build>'))
    refused("65536 instances")

    with zipfile.ZipFile(source, "w") as archive:
        archive.writestr(model, parts[model])
        archive.writestr("Metadata/hfw_project.xml",
                         '<hfwProject version="2"><object index="0">'
                         '<paint channel="support" runs="1:10,2:3"/>'
                         '</object></hfwProject>')
    refused("support paint runs exceed", modes=(("--plate",),))
    def directory(records, repeat=False, size=None):
        with zipfile.ZipFile(source, "w") as archive:
            for name, data in parts.items():
                archive.writestr(name, data)
            for i in range(records - len(parts) - int(repeat)):
                archive.writestr(f"notes/{i:04}.txt", b"")
            if repeat:
                with warnings.catch_warnings():
                    warnings.filterwarnings("ignore", message="Duplicate name:")
                    archive.writestr("notes/0000.txt", b"")
            if size is not None:
                remaining = size - sum(46 + len(n.encode()) for n in archive.namelist())
                for entry in archive.infolist():
                    entry.comment = b"x" * min(remaining, 65535)
                    remaining -= len(entry.comment)
                assert remaining == 0

    directory(4096, size=4 << 20)
    result = run()
    if result.returncode or "verify RESULT PASS" not in result.stdout or not output.stat().st_size:
        raise SystemExit(f"at-limit directory failed: {result}")
    output.unlink()
    directory(4097)
    refused("4097 entries")
    directory(4097, repeat=True)
    refused("4097 entries")
    directory(4096, repeat=True)
    refused("duplicate")
    directory(4096, size=(4 << 20) + 1)
    refused("directory exceeds 4 MiB")
    print("3MF: directory and metadata boundaries verified; duplicates, damaged settings,"
          " excess copies and paint refused.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(sys.argv[1], Path(tmp))
