#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Make dxcc_squares.txt, the table `fts_core::squares` reads.

    python3 make_dxcc_squares.py path/to/jtdx_contest/geodata/dxcc_grids.json > dxcc_squares.txt

The source is JTDX_CONTEST's table of the grid squares each DXCC entity occupies
(https://github.com/ce3tsk/jtdx_contest, `geodata/dxcc_grids.json`, by Tihomir Sokcevic CE3TSK), cut by
its `make_dxcc_grids.py` from cty.dat, Natural Earth, the US Census state boundaries and Wikidata. The file
it was made from is named in the header this writes, with its SHA256.

What is changed on the way:

* the key of an entity is its primary prefix in cty.dat without the `*` of a WAE-only entity, in upper
  case (`*IT9` is `IT9`, `VP8/h` is `VP8/H`): how `fts_core::cty` names it;
* Crimea. Natural Earth draws it as it is held, so the source has its squares under European Russia,
  and under Ukraine only those the mainland and the Arabat Spit reach. Crimea is Ukraine, for DXCC as
  well, and `cty.dat` lists its `UU` prefix there: all its squares are added to `UR`. They are left
  with `UA` too, and for one reason: while Crimea is occupied, stations with Russian callsigns
  transmit from it, and the table is asked whether a message can have been sent, not whose the land is.
"""
import hashlib
import json
import re
import sys

SQUARE = re.compile(r"^[A-R]{2}[0-9]{2}$")

# Sevastopol; Yevpatoria and Tarkhankut; Perekop; Yalta, Simferopol, Sudak; Feodosia, Dzhankoi;
# the Syvash; Kerch.
CRIMEA = ["KN64", "KN65", "KN66", "KN74", "KN75", "KN76", "KN85"]


def main() -> None:
    path = sys.argv[1]
    raw = open(path, "rb").read()
    table = json.loads(raw)

    entities = {}
    for key, entity in table["entities"].items():
        name = key.lstrip("*").upper()
        if name in entities:
            sys.exit(f"{key}: a second entity of the key {name}")
        squares = set(entity["grids"])
        bad = sorted(s for s in squares if not SQUARE.match(s))
        if bad:
            sys.exit(f"{key}: not squares: {bad}")
        entities[name] = squares

    entities["UR"] |= set(CRIMEA)

    groups = {}
    for name, members in table["groups"].items():
        members = [m.lstrip("*").upper() for m in members]
        missing = [m for m in members if m not in entities]
        if missing:
            sys.exit(f"group {name}: no such entities: {missing}")
        groups[name] = members

    out = [
        "# The grid squares each DXCC entity reaches: what `fts_core::squares` reads.",
        "#",
        "# `PREFIX: SQUARE...` is one entity, by its primary prefix in cty.dat (the `*` of a WAE-only",
        "# entity dropped, upper case); a line that begins with a blank goes on with the squares of the",
        "# entity above it. `= NAME: PREFIX...` names the entities under one administration.",
        "#",
        "# Made by make_dxcc_squares.py, which is beside this file and says what it changes, from",
        "# geodata/dxcc_grids.json of JTDX_CONTEST (https://github.com/ce3tsk/jtdx_contest), by Tihomir",
        "# Sokcevic CE3TSK:",
        f"#   version {table['version']}, built {table['built']}, sha256 {hashlib.sha256(raw).hexdigest()}",
        "# That table is derived from cty.dat (MIT licence), Natural Earth and the US Census state",
        "# boundaries (public domain) and, for the Antarctic stations, Wikidata (CC0), and claims no",
        "# rights of its own; the program that makes it is under the GNU GPL v3.",
        "",
    ]
    for name in sorted(groups):
        out.append(f"= {name}: {' '.join(groups[name])}")
    out.append("")
    for name in sorted(entities):
        squares = sorted(entities[name])
        head = f"{name}:"
        for i in range(0, len(squares), 16):
            row = " ".join(squares[i : i + 16])
            out.append(f"{head} {row}" if i == 0 else f"  {row}")
        if not squares:
            out.append(head)
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
