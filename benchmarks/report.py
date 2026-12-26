"""Rebuild the tables and SVG figures offline with Python 3.10+ (standard library)."""
import csv
import math
import sys
from html import escape
from pathlib import Path
from statistics import mean, median


def load(path):
    with path.open(encoding="utf-8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    for index, row in enumerate(rows, 1):
        assert int(row["run"]) == index
        for key, value in row.items():
            if key.endswith(("_us", "_bytes")) and value:
                row[key] = int(value)
                assert row[key] >= 0
        if "status" in row:
            assert row["menu_us"] <= row["action_us"] <= row["panel_us"] <= row["complete_us"]
            assert row["status"] in {"ok", "error", "incomplete"}
            if row["status"] == "ok":
                assert row["panel_us"] <= row["first_us"] <= row["complete_us"]
                assert int(row["characters"]) > 0
    return rows


def series(rows, key, origin=None):
    divisor = 1024**2 if key.endswith("_bytes") else 1000
    return [(row[key] - (row[origin] if origin else 0)) / divisor for row in rows]


def summary(path, groups):
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(["metric", "unit", "n", "min", "median", "mean", "p95", "max"])
        for label, unit, data in groups:
            if not data:
                continue
            n = len(data)
            p95 = sorted(data)[math.ceil(n * 0.95) - 1] if n >= 20 else None
            values = (min(data), median(data), mean(data), p95, max(data))
            writer.writerow([label, unit, n, *("" if v is None else f"{v:.3f}" for v in values)])
    print(path.read_text(encoding="utf-8"))


INK, SUB, GRID = "#f2f6ff", "#aebed4", "#26344a"
BLUE, ICE, AMBER = "#378aff", "#91deff", "#ffc280"


class Figure:
    def __init__(self, height, title, subtitle):
        self.tags = [
            f'<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="{height}" '
            f'viewBox="0 0 1080 {height}" role="img">',
            f"<title>{escape(title)}</title><desc>{escape(subtitle)}</desc>",
            '<rect width="100%" height="100%" fill="#0b1321"/>',
            '<g font-family="Segoe UI,Helvetica,Arial,sans-serif">',
        ]
        self.text(36, 53, title, 30, INK, weight=700)
        self.text(36, 88, subtitle, 19, SUB)

    def text(self, x, y, label, size=19, color=INK, align="start", weight=400):
        self.tags.append(f'<text x="{x:.2f}" y="{y}" font-size="{size}" fill="{color}" '
                         f'font-weight="{weight}" text-anchor="{align}">{escape(str(label))}</text>')

    def line(self, x1, y1, x2, y2, color=GRID, width=1):
        self.tags.append(f'<path d="M{x1:.2f} {y1} L{x2:.2f} {y2}" '
                         f'stroke="{color}" stroke-width="{width}"/>')

    def dot(self, x, y, radius, color):
        self.tags.append(f'<circle cx="{x:.2f}" cy="{y}" r="{radius}" fill="{color}"/>')

    def axis(self, left, right, bottom, limit, steps):
        for i in range(steps + 1):
            x = left + i / steps * (right - left)
            self.line(x, 153, x, bottom)
            self.text(x, bottom + 30, f"{limit * i / steps:g}", 17, SUB, "middle")
        return lambda v: left + v / limit * (right - left)

    def save(self, path):
        path.write_text("\n".join(self.tags + ["</g>", "</svg>", ""]), encoding="utf-8", newline="\n")


def local_figure(path, rows):
    fig = Figure(428, "Startup and local recognition",
                 "Milliseconds  /  The line spans the observed range. Each dot is a run; the diamond marks the median.")
    limit = 25 * math.ceil(max(max(data) for _, data in rows) / 25)
    scale = fig.axis(313, 888, 366, limit, 5)
    fig.text(36, 135, "MEASUREMENT", 15, SUB, weight=700)
    fig.text(1040, 135, "MEDIAN", 15, SUB, "end", 700)
    for i, (name, values) in enumerate(rows):
        y = 179 + 54 * i
        fig.text(36, y + 7, name, 20, INK, weight=600)
        fig.line(313, y, 888, y)
        fig.line(scale(min(values)), y, scale(max(values)), y, BLUE, 3)
        for j, value in enumerate(values):
            fig.dot(scale(value), y + (j % 5 - 2) * 3, 3, BLUE)
        mid = scale(median(values))
        fig.tags.append(f'<path d="M{mid:.2f} {y-10} l9 10 -9 10 -9 -10Z" fill="{ICE}"/>')
        fig.text(1040, y + 7, f"{median(values):.2f} ms", 21, ICE, "end", 700)
    fig.save(path)


def cloud_figure(path, rows):
    n = len(rows)
    ok = sum(row["status"] == "ok" for row in rows)
    fig = Figure(224 + 50 * n, "Solve  /  Live Groq requests",
                 f"Milliseconds from mouse release  /  {ok} of {n} completed. The light segment shows time after first text.")
    limit = math.ceil(max(row["complete_us"] for row in rows) / 100_000) * 100
    scale = fig.axis(156, 728, 159 + 50 * n, limit, 5)
    fig.text(36, 135, "ATTEMPT", 15, SUB, weight=700)
    fig.text(887, 135, "FIRST TEXT", 15, SUB, "end", 700)
    fig.text(1040, 135, "END", 15, SUB, "end", 700)
    for i, row in enumerate(rows):
        y = 184 + 50 * i
        fig.text(36, y + 7, f"#{i + 1:02}", 20, INK, weight=600)
        end = row["complete_us"] / 1000
        if row["status"] == "ok":
            first = row["first_us"] / 1000
            fig.line(156, y, scale(first), y, BLUE, 16)
            fig.line(scale(first), y, scale(end), y, ICE, 16)
            fig.text(887, y + 7, f"{first:.2f}", 21, INK, "end")
            color = ICE
        else:
            fig.line(156, y, scale(end), y, AMBER, 4)
            fig.dot(scale(end), y, 6, AMBER)
            fig.text(887, y + 7, "Error", 20, AMBER, "end")
            color = AMBER
        fig.text(1040, y + 7, f"{end:.2f}", 21, color, "end", 700)
    fig.save(path)


def report(folder, destination):
    destination.mkdir(exist_ok=True, parents=True)
    startup = load(folder / "startup.csv")
    ocr = load(folder / "ocr.csv")
    attempts = [r for p in sorted(folder.glob("solve*.csv")) for r in load(p)]
    assert startup and ocr and all(r["status"] == "ok" for r in ocr)
    local = [
        ("Launch to tray", series(startup, "ready_us")),
        ("Release to toolbar", series(ocr, "menu_us")),
        ("Release to OCR panel", series(ocr, "panel_us")),
        ("Release to OCR text", series(ocr, "complete_us")),
    ]
    groups = [(label, "ms", values) for label, values in local]
    groups.extend([
        ("Read text to OCR text", "ms", series(ocr, "complete_us", "action_us")),
        ("Working set at startup", "MiB", series(startup, "working_set_bytes")),
        ("Private commit at startup", "MiB", series(startup, "private_bytes")),
    ])
    local_figure(destination / "local.svg", local)
    if attempts:
        ok = [r for r in attempts if r["status"] == "ok"]
        print(f"Live completions: {len(ok)}/{len(attempts)}; "
              f"literal matches: {sum(r['contains_expected'] == 'true' for r in ok)}/{len(ok)}")
        groups.append(("Release to Solve panel", "ms", series(attempts, "panel_us")))
        for label, origin in (("Release", None), ("Solve", "action_us")):
            groups.append((f"{label} to first AI text", "ms", series(ok, "first_us", origin)))
            groups.append((f"{label} to full AI text", "ms", series(ok, "complete_us", origin)))
        groups.append(("First to full AI text", "ms", series(ok, "complete_us", "first_us")))
        cloud_figure(destination / "groq.svg", attempts)
    summary(destination / "summary.csv", groups)


if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    if len(sys.argv) == 1:
        report(here / "data", here)
    elif len(sys.argv) == 3:
        report(Path(sys.argv[1]), Path(sys.argv[2]))
    else:
        sys.exit("Usage: python report.py [input-directory output-directory]")
