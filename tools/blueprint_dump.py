# -*- coding: utf-8 -*-
"""Печатает компактное дерево вкладок из blueprint_settings.json.

Запуск: python tools/blueprint_dump.py [blueprint_settings.json] [tab_index ...]
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def line(n: dict, depth: int) -> str:
    props = n.get("props") or {}
    txt = str(props.get("text") or props.get("value") or "")
    txt = txt.replace("\n", "\\n")
    if len(txt) > 70:
        txt = txt[:67] + "..."
    style = props.get("style") or ""
    g = n.get("grid_info") or {}
    if g:
        lay = "r{}c{}/{}".format(g.get("row"), g.get("column"), g.get("sticky") or "-")
        if g.get("padx") not in (None, "0", "(0, 0)"):
            lay += " padx=" + str(g.get("padx"))
        if g.get("pady") not in (None, "0", "(0, 0)"):
            lay += " pady=" + str(g.get("pady"))
        if g.get("columnspan") not in (None, "1"):
            lay += " colspan=" + str(g.get("columnspan"))
    else:
        lay = n.get("manager") or "-"
    geo = n.get("geometry") or {}
    w = geo.get("logical_width")
    h = geo.get("logical_height")
    parts = [
        "  " * depth,
        n.get("class", "?"),
        "[%s]" % style if style else "",
        "«%s»" % txt if txt else "",
        "|", lay,
        "| {}x{}".format(w, h),
        "|", n.get("size_mode", ""),
        "" if geo.get("visible", True) else "| HIDDEN",
    ]
    return " ".join(p for p in parts if p)


def walk(n: dict, depth: int, out: list[str]) -> None:
    out.append(line(n, depth))
    for c in n.get("children", []):
        walk(c, depth + 1, out)


def main() -> int:
    args = sys.argv[1:]
    path = None
    if args and not args[0].isdigit():
        path = Path(args.pop(0))
    if path is None or not path.exists():
        path = Path(r"D:\projects\labforge\tools\blueprint_settings.json")
    data = json.load(open(path, encoding="utf-8"))
    tabs = data.get("tabs", [])
    wanted = [int(x) for x in args] if args else list(range(len(tabs)))
    print("ui_scale:", data.get("ui_scale"), "tabs:", len(tabs))
    for t in tabs:
        if t["index"] not in wanted:
            continue
        sc = t.get("scroll") or {}
        yv = sc.get("yview_top") or [0, 1]
        print("\n===== TAB {}  видно {:.0f}%  canvas_h={} =====".format(
            t["index"], (yv[1] - yv[0]) * 100, sc.get("canvas_height")))
        out: list[str] = []
        walk(t["tree"], 0, out)
        print("\n".join(out))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
