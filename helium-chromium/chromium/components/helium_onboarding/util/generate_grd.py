#!/usr/bin/env python3
"""Generate Chromium GRIT resources.grd for Netto's static OLED onboarding bundle."""

import os
import re
import sys
from pathlib import Path


def make_id(rel_posix: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9]+", "_", rel_posix).strip("_").upper()
    return f"IDR_HELIUM_ONBOARDING_{cleaned}"


def main() -> int:
    dist_dir = Path(sys.argv[1]).resolve()
    out_grd = Path(sys.argv[2]).resolve()
    out_grd.parent.mkdir(parents=True, exist_ok=True)

    includes = []
    for path in sorted(dist_dir.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(dist_dir).as_posix()
        rel_from_grd = os.path.relpath(path, out_grd.parent).replace("\\", "/")
        res_id = make_id(rel)
        includes.append(
            f'      <include name="{res_id}" file="{rel_from_grd}" resource_path="{rel}" use_base_dir="false" type="BINDATA" />'
        )

    xml = "\n".join([
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<grit latest_public_release="0" current_release="1">',
        "  <outputs>",
        '    <output filename="grit/helium_onboarding_generated.h" type="rc_header">',
        "      <emit emit_type='prepend'></emit>",
        "    </output>",
        '    <output filename="grit/helium_onboarding_generated_map.cc" type="resource_file_map_source" />',
        '    <output filename="grit/helium_onboarding_generated_map.h" type="resource_map_header" />',
        '    <output filename="helium_onboarding_generated.pak" type="data_package" />',
        "  </outputs>",
        "  <release seq=\"1\">",
        "    <includes>",
        *includes,
        "    </includes>",
        "  </release>",
        "</grit>",
        "",
    ])
    out_grd.write_text(xml, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
