#!/usr/bin/env python3
#
# Copyright (c) 2026 Luna
# Distributed under the terms of GPL-2 License.
#
# File: langstats.py - How much of the code is in each language
#
# Like the language bar on GitHub: it adds up the bytes of the source files
# that git tracks, by language, leaving out vendor/ and the assets. It draws
# the bar in docs/languages.svg and writes the table into README.md, between
# the "languages" markers. Run it with "make languages", before a release.
#

import os
import subprocess
import sys

README = "README.md"
SVG = "docs/languages.svg"
START = "<!-- languages:start -->"
END = "<!-- languages:end -->"

# Name and color of each language, the colors are the ones GitHub uses
LANGUAGES = {
    ".rs": ("Rust", "#dea584"),
    ".s": ("Assembly", "#6e4c13"),
    ".c": ("C", "#555555"),
    ".h": ("C", "#555555"),
    ".py": ("Python", "#3572a5"),
    ".pl": ("Perl", "#0298c3"),
    ".sh": ("Shell", "#89e051"),
    ".html": ("HTML", "#e34c26"),
    ".js": ("JavaScript", "#f1e05a"),
    "Makefile": ("Makefile", "#427819"),
    "Dockerfile": ("Dockerfile", "#384d54"),
}

SKIP_DIRS = ("vendor/", "assets/", "docs/")


def language_of(path):
    name = os.path.basename(path)

    if name in LANGUAGES:
        return LANGUAGES[name]

    return LANGUAGES.get(os.path.splitext(name)[1])


def count():
    files = subprocess.run(["git", "ls-files"], capture_output=True, text=True, check=True).stdout.split()
    sizes = {}
    colors = {}

    for path in files:
        lang = language_of(path)

        if not lang or path.startswith(SKIP_DIRS) or not os.path.isfile(path):
            continue

        name, color = lang
        sizes[name] = sizes.get(name, 0) + os.path.getsize(path)
        colors[name] = color

    total = sum(sizes.values())
    stats = sorted(((size * 100 / total, name, colors[name], size) for name, size in sizes.items()), reverse=True)

    return stats, total


def write_svg(stats):
    width, bar_y, bar_h = 640, 8, 10
    parts = []
    x = 0.0

    # The bar, with each language as wide as its share
    for percent, name, color, _ in stats:
        w = width * percent / 100
        parts.append('<rect x="%.2f" y="%d" width="%.2f" height="%d" fill="%s"/>' % (x, bar_y, w, bar_h, color))
        x += w

    # The legend below it, in rows of 4
    for i, (percent, name, color, _) in enumerate(stats):
        lx = (i % 4) * 160
        ly = 40 + (i // 4) * 22
        parts.append('<circle cx="%d" cy="%d" r="5" fill="%s"/>' % (lx + 6, ly - 4, color))
        parts.append('<text x="%d" y="%d">%s <tspan fill="#8b949e">%.1f%%</tspan></text>' % (lx + 16, ly, name, percent))

    height = 40 + ((len(stats) + 3) // 4) * 22 - 8

    svg = "\n".join([
        '<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" viewBox="0 0 %d %d">' % (width, height, width, height),
        '<style>text { font: 13px sans-serif; fill: #57606a; }</style>',
        '<clipPath id="round"><rect y="%d" width="%d" height="%d" rx="5"/></clipPath>' % (bar_y, width, bar_h),
        '<g clip-path="url(#round)">',
        *parts[:len(stats)],
        '</g>',
        *parts[len(stats):],
        '</svg>',
        '',
    ])

    with open(SVG, "w") as f:
        f.write(svg)


def write_readme(stats, total):
    lines = [
        START,
        '<img src="%s" width="640" alt="Languages">' % SVG,
        "",
        "| Language | Share | Size |",
        "|---|---:|---:|",
        *["| %s | %.1f%% | %.1f KB |" % (name, percent, size / 1024) for percent, name, _, size in stats],
        "",
        "Counted by `tools/langstats.py` (`make languages`) from %.0f KB of source, without vendor/ and the assets." % (total / 1024),
        END,
    ]

    with open(README) as f:
        text = f.read()

    if START in text and END in text:
        before = text[:text.index(START)]
        after = text[text.index(END) + len(END):]
        text = before + "\n".join(lines) + after
    else:
        sys.exit("%s: add the %s and %s markers where the languages go" % (README, START, END))

    with open(README, "w") as f:
        f.write(text)


def main():
    stats, total = count()

    for percent, name, _, size in stats:
        print("%-12s %5.1f%%  %8d bytes" % (name, percent, size))

    write_svg(stats)
    write_readme(stats, total)
    print("Updated %s and %s" % (SVG, README))


main()
