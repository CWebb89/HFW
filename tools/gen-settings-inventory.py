#!/usr/bin/env python3
"""Build the cross-slicer name inventory offline; --check never changes files."""

import argparse
import ast
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CONFIG = ROOT / "crates/config"
DOCS = ROOT / "docs"
SCOPES = {"process": "Print", "filament": "Filament", "printer": "Printer"}
STATES = ("mapped", "partial", "recognised", "unknown", "n/a")


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def dialect():
    """Read only the generated arrays of string literals. The Rust test checks every lookup."""
    text = (CONFIG / "src/dialect_table.rs").read_text(encoding="utf-8")

    def array(name):
        body = text.split(f"pub const {name}:")[1].split("= &[", 1)[1].split("];", 1)[0]
        items = ast.literal_eval("[" + body + "]")
        if name in {"RENAMES", "APPLIED", "PARTIAL"}:
            return dict(reversed(items))
        return set(items)

    engine, renames, applied, partial, native, orca_only = map(
        array, ("ENGINE_NAMES", "RENAMES", "APPLIED", "PARTIAL", "NATIVE", "ORCA_ONLY")
    )

    def resolve(key):
        name = renames.get(key, key)
        if key in native:
            target = key
        elif name in native:
            target = name
        else:
            target = applied.get(name, partial.get(name))
        if target:
            return ("partial" if name in partial else "mapped"), target
        if name in engine or key in orca_only:
            return "recognised", "-"
        return "unknown", "-"

    return native, renames, engine | orca_only | applied.keys() | partial.keys(), resolve


def panels(app, surface):
    result = {}
    extra = app["extra_types"]
    if app["layout"].keys() != SCOPES.keys() or extra.keys() & surface.keys():
        raise ValueError("unexpected tabs or ambiguous app and HFW rows")
    for tab, pages in app["layout"].items():
        for page, sections in pages.items():
            for section, keys in sections.items():
                for key in keys:
                    if key in result or (key not in extra and key not in surface):
                        raise ValueError(f"duplicate or unaccounted NextLayer row: {key}")
                    result[key] = (tab, page, section)
    if extra.keys() - result.keys():
        raise ValueError("unplaced NextLayer extras; review the layout")
    return result


def inventory(inputs):
    app = inputs["nextlayer"]
    surface_doc = read_json(CONFIG / "assets/settings-surface.json")
    surface = {s["name"]: s for s in surface_doc["settings"]}
    if len(surface) != surface_doc["counts"]["settings"]:
        raise ValueError("duplicate or missing surface rows")
    layout = panels(app, surface)
    native, renames, known, resolve = dialect()
    sources = {
        "app": layout.keys(),
        "surface": surface.keys(),
        "native": native,
        "rename": renames.keys(),
        "dialect": known,
        "profile": set(read_json(CONFIG / "assets/dialect.json")["orca_names"]),
        "orca": set(inputs["orca"]["keys"]),
        "prusa": set(inputs["prusa"]["keys"]),
    }
    keys = set().union(*sources.values())
    links = {}
    for key in app["extra_types"]:
        raw = key.removeprefix("orca_")
        if raw != key and raw in sources["orca"]:
            links[key] = raw
            links[raw] = key

    panel_targets = {resolve(key)[1] for key in layout} - {"-"}
    rows = []
    for key in sorted(keys):
        tab, page, section = layout.get(key, ("-", "-", "-"))
        item = surface.get(key, {})
        scope = item.get("location", SCOPES.get(tab, "-"))
        ledger = item.get("status", "-")
        intake, target = resolve(key)
        state = "n/a" if ledger == "n/a" else intake
        if key in layout:
            match = "exact"
        elif key in links:
            match = "prefix"
        elif target in panel_targets:
            match = "shared"
        else:
            match = "none"
        flags = []
        if tab != "-" and state != "n/a" and scope != SCOPES[tab]:
            if (tab, key) != ("printer", "nozzle_diameter"):
                flags.append("scope")
        if ledger not in ("-", "n/a") and ledger != {
            "mapped": "applied", "partial": "partial", "recognised": "missing",
        }.get(intake):
            flags.append("ledger")
        if key in app["extra_types"] and intake == "unknown" and key in links and resolve(links[key])[1] != "-":
            flags.append("candidate")
        rows.append({
            "key": key, "intake": intake, "native": target,
            "sources": ",".join(tag for tag, names in sources.items() if key in names),
            "tab": tab, "page": page, "section": section,
            "type": app["extra_types"].get(key, item.get("type", "-")),
            "scope": scope, "object": str(item.get("per_object", "-")).lower(),
            "ledger": ledger, "counterpart": links.get(key, "-"),
            "panel_match": match, "review": ",".join(flags) or "-", "state": state,
        })
    return rows


def tsv(rows):
    lines = ["\t".join(rows[0])]
    for row in rows:
        if not re.fullmatch("[A-Za-z0-9_]+", row["key"]) or any(
            not value or re.search(r"[\r\n\t]", value) for value in row.values()
        ):
            raise ValueError(f"invalid inventory row: {row['key']}")
        lines.append("\t".join(row.values()))
    return "\n".join(lines) + "\n"


def summary(inputs, rows):
    app = inputs["nextlayer"]
    by_key = {r["key"]: r for r in rows}
    panel = [r for r in rows if r["tab"] != "-"]

    unknown = [r for r in panel if r["state"] == "unknown"]
    unprefixed = [
        by_key[r["key"].removeprefix("orca_")] for r in unknown
        if r["key"].startswith("orca_") and r["key"].removeprefix("orca_") in by_key
    ]

    def count(title, group, field="state"):
        totals = Counter(row[field] for row in group)
        numbers = [sum(totals.values()), *(totals[state] for state in STATES)]
        return "| " + title + " | " + " | ".join(map(str, numbers)) + " |"

    exports = set(inputs["orca"]["keys"]) | set(inputs["prusa"]["keys"])
    matches = Counter(by_key[key]["panel_match"] for key in exports)

    def flagged(flag):
        return [r for r in panel if flag in r["review"].split(",")]

    table = [
        "| Source | Names | Mapped | Partial | Recognised | Unknown | N/A |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]
    lines = [
        "# Settings inventory: NextLayer, HFW, OrcaSlicer and PrusaSlicer", "",
        "Generated by `python3 tools/gen-settings-inventory.py`. Do not edit by hand.", "",
        f"**[Filter the complete inventory](settings-inventory.tsv)** — {len(rows)} distinct "
        "spellings, not distinct features. Search by key or filter by tab, page, source or review.",
        "This measures name resolution **before** value conversion. No row proves a saved "
        "override, print quality or even a change in G-code.", "",
        "## NextLayer controls", "",
        f"Layout at `{app['revision'][:12]}` (app pin `{app['hfw_pin']}`), classified against "
        "this HFW tree, not a running desktop. N/A overrides the intake class here only.", "",
        *table,
    ]
    for tab, pages in app["layout"].items():
        for page in pages:
            lines.append(count(f"{tab.title()} / {page}", (
                r for r in panel if (r["tab"], r["page"]) == (tab, page)
            )))
    lines.extend([
        count("**All controls**", panel), "",
        "### Why a desktop control can be unknown", "",
        "The desktop can save a preset field even when HFW has no rule for that spelling. "
        f"Of {len(unknown)} unknown panel keys, {len(unprefixed)} have an inventoried name "
        "after removing `orca_`. This is a diagnostic comparison, not an alias rule. "
        "Check units, scope and output before connecting controls.", "",
        *table,
        count("Without the app prefix", unprefixed, "intake"), "",
        "## Exported names and HFW inputs", "",
        "These sets overlap. A default FFF export includes metadata and can omit optional, "
        "vendor-specific and conditional settings. This is not a count of everything in either UI.", "",
        *table,
    ])
    for tag, title in [
        ("orca", "OrcaSlicer " + inputs["orca"]["version"]),
        ("prusa", "PrusaSlicer " + inputs["prusa"]["version"]),
        ("surface", "HFW settings surface"), ("native", "HFW native names"),
        ("profile", "Historical Orca profile snapshot"),
    ]:
        lines.append(count(title, (r for r in rows if tag in r["sources"].split(",")), "intake"))
    lines.extend([
        count("**Union of all sources**", rows, "intake"), "",
        f"Across the two exports, **{len(exports)} unique names**: {matches['exact']} match "
        f"a panel key exactly, {matches['prefix']} match after removing the app prefix, "
        f"{matches['shared']} more share an HFW target with a panel key, and "
        f"**{matches['none']} have no such match**. These are lookup hints, not semantic equivalence.",
        "Filter export rows by `panel_match` (`exact`, `prefix`, `shared`, `none`) in that priority order.", "",
        "## What to review", "",
        "- **Mapped**: verify the intended value, units, overrides and actual output. "
        "**Partial**: test where semantics differ. **Recognised**: no direct assignment. "
        "**Unknown**: check spelling and ownership before adding behavior. "
        "**N/A**: currently excluded, not supported.",
        "- Filter `review` for the following overlapping checks. They are leads, not proven failures.",
        f"- **scope** ({len(flagged('scope'))}): displayed tab differs from the preset save "
        "location after the machine nozzle exception. Test save and reopen.",
        f"- **ledger** ({len(flagged('ledger'))}): the [surface ledger](SETTINGS-LEDGER.md) "
        "and resolver disagree. Review the semantics, not just the label.",
        "- Check editor types too: a toggle cannot express a signed contour correction and "
        "a whole-number editor cannot express fractional flow.",
        f"- **candidate** ({len(flagged('candidate'))}): the exported spelling maps, but the "
        "app uses a separate name. Do not strip prefixes automatically: an internal-only "
        "bridge control is not necessarily the global bridge control.", "",
        "| App key | Orca export | HFW target for export |",
        "|---|---|---|",
    ])
    for row in flagged("candidate"):
        other = by_key[row["counterpart"]]
        lines.append(f"| `{row['key']}` | `{other['key']}` | `{other['native']}` |")
    lines.extend([
        "", "## Reading the file", "",
        "- `intake` and `native` describe the exact key at HFW's preset resolver. "
        "A dash means absent. Separate post-processing (such as selected plate temperatures) "
        "can still use a name; an accepted name can still fail validation.",
        "- `sources` lists literal membership: app layout, HFW surface, native parser names, "
        "rename inputs, dialect names, historical profile names and the two stock exports. "
        "Check `counterpart` (exact Orca prefix match) and shared native targets before counting gaps.",
        "- `type`, `scope` and `object` describe the surface or app editor, not the export. "
        "`ledger` is the surface status. `state` is intake except for excluded rows.",
        "- Use the [refresh instructions](../tools/SETTINGS.md) to check external inputs. "
        "The standalone gate checks the frozen snapshot and every resolver result, not live versions.",
    ])
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    inputs = read_json(ROOT / "tools/settings-inputs.json")
    rows = inventory(inputs)
    for name, content in [
        ("settings-inventory.tsv", tsv(rows)),
        ("SETTINGS-INVENTORY.md", summary(inputs, rows)),
    ]:
        path = DOCS / name
        if args.check:
            if not path.exists() or path.read_bytes() != content.encode():
                raise SystemExit(f"stale {name}: run python3 tools/gen-settings-inventory.py")
        else:
            path.write_text(content, encoding="utf-8")
    print(f"Settings inventory: {len(rows)} distinct spellings, {sum(r['tab'] != '-' for r in rows)} controls.")


if __name__ == "__main__":
    main()
