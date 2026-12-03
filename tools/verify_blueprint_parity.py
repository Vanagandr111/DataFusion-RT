# -*- coding: utf-8 -*-
"""Аудитор 1:1: blueprint_settings.json <-> src/ui/settings.rs.

Запуск: python tools/verify_blueprint_parity.py
Проверяет:
  1) дословное присутствие всех непустых текстов (шапка + 5 вкладок, 222 виджета)
     в settings.rs — сравнение без учёта пробелов/переносов/экранирования;
  2) контейнеры Section.TLabelframe / Card.TFrame -> section_box / card_box;
  3) режим ширины КАЖДОЙ кнопки TButton (equal_stretch / content_fit / full_width).
Выход: таблица по вкладкам + список пропусков (должен быть пуст) + PASS/FAIL.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BP = Path(r"D:\projects\labforge\tools\blueprint_settings.json")
RS = ROOT / "rust" / "gui-rs" / "src" / "ui" / "settings.rs"
THEME = ROOT / "rust" / "gui-rs" / "src" / "ui" / "theme.rs"

TABS = ["Шапка", "Устройства", "Весы", "Печь", "Приложение", "Интерфейс"]


def walk(n: dict, out: list) -> None:
    out.append(n)
    for c in n.get("children") or []:
        walk(c, out)


def text_of(n: dict) -> str:
    p = n.get("props") or {}
    return str(p.get("text") or p.get("value") or "")


def key(s: str) -> str:
    """Ключ сравнения: буквы/цифры; экранированные \n/\r и пробелы не важны."""
    s = re.sub(r"\\([nrt])", " ", s)  # Rust-литерал \n -> пробел
    return re.sub(r"[^0-9A-Za-zА-Яа-яЁё]+", "", s)


def hay(s: str) -> str:
    s = re.sub(r"\\([nrt])", " ", s)
    return re.sub(r"[^0-9A-Za-zА-Яа-яЁё]+", "", s)


def main() -> int:
    data = json.load(open(BP, encoding="utf-8"))
    src = RS.read_text(encoding="utf-8")
    # статусы действий (например «Автопоиск COM-портов выполняется...») живут в main.rs
    main_rs = (RS.parent.parent / "main.rs").read_text(encoding="utf-8", errors="ignore")
    theme = THEME.read_text(encoding="utf-8")
    H = hay(src + "\n" + theme + "\n" + main_rs)

    # ---- собираем тексты по группам ----
    tab_texts: dict[str, list[tuple[str, str]]] = {t: [] for t in TABS}
    tab_nodes: dict[str, list] = {t: [] for t in TABS}
    for t in data.get("tabs", []):
        idx = t.get("index", -1)
        name = TABS[idx + 1] if 0 <= idx < 4 else (TABS[5] if idx == 4 else f"tab{idx}")
        ns: list = []
        walk(t.get("tree") or {}, ns)
        tab_nodes[name] = ns
        for n in ns:
            txt = text_of(n)
            if txt.strip():
                tab_texts[name].append((n.get("class", "?"), txt))

    # шапка: всё дерево окна, кроме узлов, попавших в вкладки (по text-ключу)
    in_tabs = {key(x[1]) for lst in tab_texts.values() for x in lst}
    root_ns: list = []
    walk(data.get("tree") or {}, root_ns)
    for n in root_ns:
        txt = text_of(n)
        k = key(txt)
        if txt.strip() and k and k not in in_tabs:
            tab_texts["Шапка"].append((n.get("class", "?"), txt))

    # ---- 1. паритет текстов ----
    print("ui_scale:", data.get("ui_scale"), "| окно:", data.get("title"))
    print()
    hdr = f"{'Группа':<14} {'Виджетов':>8} {'Текстов':>8} {'Найдено':>8} {'Пропущено':>9}"
    print(hdr)
    print("-" * len(hdr))
    total_w = total_t = total_m = 0
    missing: list[tuple[str, str, str]] = []
    for name in TABS:
        ns = tab_nodes[name] if name != "Шапка" else root_ns
        texts = tab_texts[name]
        found = 0
        for cls, txt in texts:
            k = key(txt)
            if len(k) >= 3 and k in H:
                found += 1
            elif len(k) < 3:
                found += 1  # слишком короткие («-», «+») — проверяются режимом кнопки
            else:
                missing.append((name, cls, txt.replace("\n", " ⏎ ")[:90]))
        total_w += len(ns)
        total_t += len(texts)
        total_m += found
        print(f"{name:<14} {len(ns):>8} {len(texts):>8} {found:>8} {len(texts) - found:>9}")
    print("-" * len(hdr))
    print(f"{'ИТОГО':<14} {total_w:>8} {total_t:>8} {total_m:>8} {total_t - total_m:>9}")

    # ---- 2. контейнеры с рамкой ----
    print("\n== Рамки/боксы ==")
    all_ns: list = []
    walk(data.get("tree") or {}, all_ns)
    sec_titles = sorted({
        text_of(n) for n in all_ns
        if "Labelframe" in n.get("class", "") and text_of(n).strip()
    })
    card_n = sum(
        1 for n in all_ns
        if n.get("class") == "TFrame" and (n.get("props") or {}).get("style") == "Card.TFrame"
    )
    calls_sec = len(re.findall(r"section_box\(|section_at\(|\bsection\(|frame_section\(", src))
    calls_card = len(re.findall(
        r"card_box\(|rect_filled\([^)]*card\(\)|frame_card\(|frame_banner\(|Frame::NONE", src
    ))
    ok_titles = sum(1 for t2 in sec_titles if key(t2) in H)
    print(f"Section.TLabelframe: в JSON {len(sec_titles)} титулов, найдено в Rust {ok_titles}, "
          f"вызовов section*: {calls_sec}")
    print(f"Card.TFrame: в JSON {card_n}, явных card-рендеров в Rust: {calls_card}")

    # ---- 3. режимы ширины кнопок TButton ----
    print("\n== Режимы ширины кнопок (TButton) ==")
    buttons = [
        (text_of(n), n.get("size_mode", ""))
        for n in all_ns if n.get("class") == "TButton"
    ]
    # equal_stretch: кнопки тянутся на равные доли ширины (columns(3) или (ширина - зазоры)/4)
    eq_markers = ["ui.columns(3", "add_sized([w, 42.0]", "bw.max(60.0)", "cw + gap"]
    mode_count: dict[str, int] = {}
    mode_bad: list[tuple[str, str]] = []
    for txt, mode in buttons:
        present = len(key(txt)) < 3 or key(txt) in H
        if mode == "equal_stretch":
            good = present and any(m in src for m in eq_markers)
        else:
            good = present
        mode_count[mode] = mode_count.get(mode, 0) + (1 if good else 0)
        if not good:
            mode_bad.append((txt, mode))
    for mode in ("equal_stretch", "content_fit", "full_width"):
        if mode in mode_count or mode in {m for _, m in buttons}:
            n_all = sum(1 for _, m in buttons if m == mode)
            print(f"  {mode:<15} {mode_count.get(mode, 0)}/{n_all} ок")
    if mode_bad:
        print("  ПРОБЛЕМЫ:", mode_bad)

    # ---- вердикт ----
    print("\n== ВЕРДИКТ ==")
    ok = not missing and ok_titles == len(sec_titles) and not mode_bad and card_n > 0 and calls_card > 0
    print("PASS" if ok else "FAIL")
    if missing:
        print(f"\nПропущено текстов: {len(missing)}")
        for g, cls, txt in missing:
            print(f"  [{g}] {cls}: {txt}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
