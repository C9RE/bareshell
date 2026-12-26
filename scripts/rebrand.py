#!/usr/bin/env python3
"""Shows Bareshell where people read WinRust. Run after taking code from the original: python3 -I scripts/rebrand.py [--check]

Only the name inside string literals changes. What programs look for keeps the old one, or an installed 1.0 could not be
updated: folders, registry keys, tasks, window classes, WinRust.exe, WINRUST-LOOK codes, and links to the original project."""
import re, subprocess, sys
KEEP_FILES = ("tests/", "common/tests/", "vendor/", "tools/", "common/src/project.rs",
              "common/src/assoc.rs", "src/install/wintools_links.rs",      # names an official WinRust registered with Windows
              "common/src/names.rs")                                       # the old Start entries, to rename them
# exact literals that are identifiers, and sentences that mean the original project
KEEP = [r'^WinRust ?$', r'^✓ .*WinRust', r'uilt on WinRust', r'riginal WinRust', r'based on WinRust', r'official WinRust', r'HuhDept', r'https?://',
        r'^(Основано|Baseado|Based|Basado|Basiert|Basé|Zbudowano) .*WinRust', r'WinRust.?(に基づく|ベース|기반)', r'基于 ?WinRust', r'基於 ?WinRust', r'以 WinRust 為基礎', r'На основі WinRust', r'WinRust tabanlı',
        r'(На основе|ベースの|Temel alınan|기반) WinRust', r'^WinRust without the shit$',      # credit, and the tagline
        r'^WinRust (Notepad|Calculator|Registry Editor|Event Viewer|Device Manager|Disk Management|Player|Notifications)$', r'WinRust%20', r'^WinRust Disk decoy$',
        r'WinRust-update', r'WinRust Updater\.exe', r'WinRust Wallpapers', r'^# WinRust Quick access', r'^WinRust-(test|zip|overflow|1\.0)|=WinRust-1']
WORD = re.compile(r'(?<![\w\\/.%-])WinRust(?![\w\\/]|\.\w|\s*\\\\)', re.A)  # ASCII: a Chinese or Korean letter may touch the name
SHOWN = {  # "WinRust" alone, where it is a title on screen and not a name to look up
    "src/ui/view.rs": ['b.text("WinRust"'], "src/cli.rs": ['wide("WinRust")'], "plugins/rust-explorer/src/power.rs": ["MessageBoxW"], "plugins/rust-search/src/script/engine.rs": ["h.say("],
    "plugins/rust-search/src/store_win/paint.rs": ["text(dc"], "plugins/rust-settings/src/rows/pages.rs": ["head("], "plugins/rust-settings/src/rows/winrust_updates.rs": ["head("],
    "plugins/rust-settings/src/rows/winrust_apply.rs": ["MessageBoxW"], "plugins/topbar/src/apps/process.rs": ["MessageBoxW"], "plugins/topbar/src/fly/uninstall.rs": ["MessageBoxW"],
    "plugins/topbar/src/power/actions.rs": ["MessageBoxW"], "plugins/topbar/src/power/dialog.rs": ["ask_choice"], "common/src/install/mod.rs": ["_ =>"], "src/update/settings.rs": ['"DisplayName"'],
}
LITERAL = re.compile(r'(?<![\w\'])(?:br|r)?(#*)"((?:[^"\\]|\\.)*)"\1', re.S)

NAMES = re.compile(r'^\s*"WinRust (Notepad|Calculator|Registry Editor|Event Viewer|Device Manager|Disk Management|Player|Notifications)" =>')  # their translations

def change(path, text):
    out, hits = [], []
    for n, line in enumerate(text.split("\n"), 1):
        body = line
        if "WinRust" in line and not line.lstrip().startswith("//") and not NAMES.search(line):
            cut = re.search(r'(?<![:"])//\s', line)
            code, tail = (line[:cut.start()], line[cut.start():]) if cut and line[:cut.start()].count('"') % 2 == 0 else (line, "")
            def lit(m):
                s = m.group(2)
                shown = any(x in line for x in SHOWN.get(path, []))
                if any(re.search(k, s) for k in KEEP) and not (s == "WinRust" and shown): return m.group(0)
                new = WORD.sub("Bareshell", s)
                if new != s: hits.append((n, new))
                return m.group(0).replace(s, new) if new != s else m.group(0)
            body = LITERAL.sub(lit, code) + tail
        out.append(body)
    return "\n".join(out), hits

files = [f for f in subprocess.check_output(["git", "ls-files", "*.rs"], text=True).split() if not f.startswith(KEEP_FILES)]
total = 0
for f in files:
    text = open(f, encoding="utf-8", newline="").read()
    if "WinRust" not in text: continue
    new, hits = change(f, text)
    total += len(hits)
    for n, h in hits:
        if "--list" in sys.argv: print(f"{f}:{n}: {h[:150]}")
    if hits and not {"--check", "--list"} & set(sys.argv): open(f, "w", encoding="utf-8", newline="").write(new)
print(total, "names" + (" still to change" if "--check" in sys.argv else ""))
sys.exit(1 if "--check" in sys.argv and total else 0)
