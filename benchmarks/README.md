# SSAI performance measurements

[Project](../README.md) · [Release v0.7.3](https://github.com/atesaltnk/ssai/releases/tag/v0.7.3) · [Raw observations](data) · [Summary CSV](summary.csv) · [Test harness](../src/ui/benchmark.rs) · [Figure generator](report.py)

**26 December 2026 · Windows x64 · SSAI 0.7.3**

The measurements answer two questions: how quickly can a configured user launch SSAI, and how long after a selection does readable text appear? Startup uses the shipping executable. Selection tests drive the native UI in an optimized Rust test process with a synthetic screen.

## Local results

![Startup, toolbar, panel and OCR display latency with individual observations](local.svg)

| Interval | Runs | Minimum | Median | Mean | P95 | Maximum |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Launch → tray ready | 21 | 34.32 | **39.25** | 45.70 | 62.98 | 140.97 |
| Release → toolbar | 21 | 15.99 | **16.20** | 16.30 | 16.82 | 16.98 |
| Release → OCR panel | 21 | 49.27 | **49.46** | 51.10 | 66.02 | 66.36 |
| Release → OCR text | 21 | 65.88 | **66.18** | 69.35 | 82.81 | 99.56 |
| Read text → OCR text | 21 | 49.42 | **49.98** | 53.05 | 66.64 | 83.25 |

Times are in milliseconds. All 21 OCR runs produced text containing `32`. The first visible OCR text was also the full result in every run. A single startup took 140.97 ms; it is included in the distribution. P95 is the 20th sorted value for 21 observations.

| Footprint | Minimum | Median | Maximum |
| --- | ---: | ---: | ---: |
| Working set at tray readiness | 8.184 MiB | **8.207 MiB** | 8.234 MiB |
| Private commit at tray readiness | 1.609 MiB | **1.629 MiB** | 1.668 MiB |
| Portable executable | | **878,080 bytes (857.5 KiB)** | |

The working set includes shared resident pages. Private commit counts committed private memory, including pages that may be outside RAM. The two measures overlap. These are snapshots immediately after startup; capture buffers, an open result panel and OCR can change memory use.

Source: [21 launches](data/startup.csv) and [21 local selections](data/ocr.csv).

## Live AI results

![Each Groq request from release to first displayed text and completion, including the failed request](groq.svg)

The test sent the same equation to Groq with the English **Solve** prompt. Four streams completed. For those four, the median delay from mouse release was **524.73 ms to first displayed text** and **541.28 ms to completion**. From the action itself, the medians were **508.20 ms** and **524.84 ms**. The median interval between first and full text was **16.84 ms**, about one refresh on this display.

| Attempt | Batch / row | Panel (ms) | First text (ms) | End (ms) | Output characters | Literal `x=5` |
| ---: | --- | ---: | ---: | ---: | ---: | --- |
| 1 | [A / 1](data/solve-a.csv) | 50.261 | 533.270 | 550.076 | 28 | Yes |
| 2 | [A / 2](data/solve-a.csv) | 50.016 | 533.406 | 549.500 | 32 | No |
| 3 | [A / 3](data/solve-a.csv) | 49.909 | — | 167.018 (error) | — | — |
| 4 | [B / 1](data/solve-b.csv) | 33.987 | 516.197 | 533.061 | 32 | Yes |
| 5 | [B / 2](data/solve-b.csv) | 33.207 | 382.284 | 399.227 | 44 | Yes |

All three time columns start at mouse release. Attempt 3 reached the error path before any AI answer. Its CSV character count reflects the text control, which can contain a local OCR preview. The failure cause was not recorded. The failure remains in the graph and attempt count; only completed answers contribute to answer latency.

The literal check removes ASCII spaces and looks for `x=5`. It can miss equivalent formats and accept an incorrect explanation. The harness stores character counts and check results, never the answer body. Attempt 2 completed without the expected substring; its correctness is unknown.

**Limitations.** Five requests to one provider are a small sample. There is no cloud P95 or reliability estimate. Connection setup, image encoding, upload, provider queueing, inference, transport, formatting and UI presentation all contribute to these measurements. Network latency was not isolated. Larger selections, longer answers, a different connection, quota limits or another provider can materially change results.

## Environment and input

| Component | Configuration |
| --- | --- |
| Operating system | Windows 10 x64, build 19045 |
| Processor and memory | Intel Core i5-6402P, 4 cores / 4 threads, 32 GiB RAM |
| Display | 1920 × 1080, 60 Hz, 96 DPI |
| Build | Rust 1.99.1, `x86_64-pc-windows-msvc`, locked dependencies, release optimization, thin LTO |
| Cloud | Groq Free plan, `qwen/qwen3.8-27b`, streaming, `reasoning_effort: none` |
| Input | `Solve for x:   5x + 7 = 32`, 336 × 100 px, English response instruction |
| Startup binary SHA-256 | `b703c5dbf3f118fba12d008249230cab1e89e194018ab046b38097513f316d38` |

![Synthetic selection used by the native tests](../docs/selection.png)

The [fixture](../src/capture.rs) renders the equation into a 620 × 288 in-memory buffer. The test drags from `(142, 47)` to `(478, 147)`. It bypasses the desktop grab and uses the actual selection, crop, request, formatting and native text-control code. It never uploads the toolbar, tint or any desktop content. Timing starts after the drag, so shortcut handling, screen capture and the user's drag duration are outside the interval.

## Timing protocol

1. **Launch.** Start `Instant` immediately before spawning the release executable. Wait for Windows input idle, confirm the new process owns the hidden SSAI panel, verify its notification icon through `Shell_NotifyIconGetRect`, and wait for a synchronous `WM_NULL` reply. Read `K32GetProcessMemoryInfo`, post `WM_QUIT`, wait for a clean exit and pause for 250 ms. Repeat in the same desktop session. Normal OS caches remain enabled. These figures describe configured launches, with a saved key and available shortcut. First-run setup and cold boot are outside the test.
2. **Selection.** Show the synthetic image in the native overlay, simulate the drag and start a monotonic timer immediately before `WM_LBUTTONUP`. Record `menu_us` after presenting the toolbar. Record `action_us` and immediately invoke the app's number-key handler for **Read text** or **Solve**. There is no human decision delay.
3. **Presentation.** Record `panel_us` after presenting the answer window. Dispatch worker messages and check that the visible native text field contains non-whitespace characters. Record `first_us` at the first such presentation and `complete_us` after the job finishes and the final text is presented. On error, `complete_us` is the time the harness detects failure. `UpdateWindow`, `GdiFlush` and `DwmFlush` synchronize each presentation checkpoint. This approximates visibility and adds synchronization cost; no physical screen sensor was used. Short responses can arrive within a single display refresh.
4. **Sampling.** OCR uses 21 iterations in one process, spaced 250 ms apart. Groq uses two batches with two seconds between attempts within each batch. Live benchmarks disable the app's optional reconnect to cap requests at one POST per sample. Each request opens a fresh WinHTTP session. There was no cross-provider retry.
5. **Statistics.** Store integer microseconds relative to release, or relative to spawn for startup. For action-based timing, subtract `action_us` from each matching sample **before** taking the median. Convert to milliseconds by dividing by 1,000. Use the arithmetic mean, conventional median and nearest-rank P95 (`ceil(0.95 × n)`, one-based) for groups of at least 20. Byte counts use binary units.

### Run history

- An earlier [startup pilot](data/startup-pilot.csv) used input idle and a single window lookup. It stopped on the sixth launch because an idle helper thread can precede panel creation. Its first observed launch took 534.207 ms. The pilot has a different endpoint and is archived separately. The 21-run series uses the corrected window and tray checks above.
- The first live batch saved three rows before a benchmark cleanup error on the failed request. The harness now destroys windows before thread-local teardown. The second batch used the two remaining requests. The selection timer and presentation checkpoints stayed the same across both batches. All five attempts are shown.

## Reproduce the measurements

### Recalculate from the published data

From the repository root, use Python 3.10+ with the standard library. This step needs neither Windows nor a provider key and makes no network requests.

```powershell
python benchmarks/report.py
git diff -- benchmarks/summary.csv benchmarks/local.svg benchmarks/groq.svg
```

The script reads the four formal CSVs under `benchmarks/data/`, checks event ordering and emits the [summary](summary.csv) and both SVGs. The startup pilot is excluded. An empty diff means the checked-in figures match the data.

### Measure on Windows

Follow the [build prerequisites](../README.md#build-from-source). Quit the running tray app, leave the desktop unlocked and use the default Cargo target directory. The selection tests briefly display native windows. The startup test requires a previously configured key and a working global shortcut. The OCR test needs an installed Windows OCR language pack.

```powershell
.\scripts\release.ps1
cargo test --release --locked --bin ssai ui::benchmark::startup -- --ignored --exact
cargo test --release --locked --bin ssai ui::benchmark::read_text -- --ignored --exact
python benchmarks/report.py target/measurements target/report
```

**Optional live test.** This consumes up to five Groq requests. First confirm the organization is on the [Free plan](https://console.groq.com/settings/billing/plans), save the Groq key in SSAI, select Groq and quit the app. No key goes in the command line. Set the count from `1` to `5`.

```powershell
try {
    $env:SSAI_BENCH_GROQ = 'FREE'
    $env:SSAI_BENCH_RUNS = '5'
    cargo test --release --locked --bin ssai ui::benchmark::solve -- --ignored --exact
} finally {
    Remove-Item Env:SSAI_BENCH_GROQ, Env:SSAI_BENCH_RUNS -ErrorAction SilentlyContinue
}
python benchmarks/report.py target/measurements target/report
```

The harness overwrites the corresponding local CSV on each invocation. Keep batches in separate `solve-*.csv` files if you need to combine them. A failed request leaves its row in the CSV and fails the test; an observed 429 ends the batch early. Running **all** ignored tests also runs separate live provider tests. Use the exact filters above to control quota. For comparisons with v0.7.3, note that v0.9.4 enlarges small Solve images and enables Groq reasoning.
