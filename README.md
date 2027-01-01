![SSAI — Screenshot Assistant](.github/readme-cover.png)

# SSAI

**Select part of your screen and get an answer beside it.** Press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd>, drag around a question, then choose a task. Ask follow-up questions, translate the selection or give SSAI your own instructions. **Read text** works offline, even when the text in a window or image cannot be selected.

SSAI is a native Windows tray app written in Rust. The **1,022 KiB** portable x64 build of v0.9.4 includes the interface, math renderer and artwork. Windows handles OCR locally. AI answers stream from the provider you choose, so there is no model to download or dedicated GPU requirement.

**[Download for Windows x64](https://github.com/atesaltnk/ssai/releases/latest/download/ssai.exe)** · [Release notes and checksum](https://github.com/atesaltnk/ssai/releases/latest) · [Benchmarks](#benchmarks) · [Privacy](#privacy-and-data-flow) · [Build](#build-from-source)

<p align="center">
  <img src="docs/ssai-readme.gif?v=2c5a756" width="896" alt="SSAI demo showing how to configure settings, select questions, and use Solve, Explain, Read text, and Brief info">
</p>

## Get started

1. **Open `ssai.exe`** on 64-bit Windows 10 (version 1703 or later) or Windows 11. The app opens Settings on first use. No installer is required. The release is unsigned; compare its SHA-256 with the [checksum for your release](https://github.com/atesaltnk/ssai/releases) before running it.
2. **Choose how to work.** For offline OCR, leave the key field empty and choose **Save & capture**. For AI, get an [OpenRouter key](https://openrouter.ai/settings/keys) or a [Groq key](https://console.groq.com/keys), paste it into Settings and check the selected provider. Groq requires confirmation that your organization is on the [Free plan](https://console.groq.com/settings/billing/plans).
3. **Set your shortcut and answer language.** Click the shortcut and press a new combination or a function key such as <kbd>F8</kbd>. The default language follows the selection. Choose **Save & close** to leave SSAI in the notification area.
4. **Capture an area.** Press the shortcut and drag with the left mouse button. Release to show the [six actions in the toolbar](docs/selection.png). Click an action, use the keyboard shortcuts listed below, or use the arrow keys and <kbd>Enter</kbd>. The toolbar can wrap beside a tall selection. Drag again to change the crop. Right-click or press <kbd>Esc</kbd> to cancel.

| Key | Action | What you get | Processing |
| :---: | --- | --- | --- |
| `1` | **Solve** | [The answer first, followed by short numbered steps](docs/answer.png) | Cloud |
| `2` | **Explain** | [How the idea works and why, using a concrete example](docs/explain.png) | Cloud |
| `3` | **Brief info** | The main point and a useful detail | Cloud |
| `4` | **Read text** | Selectable text in the original language | Windows OCR |
| `5` | **Translate** | The text in your preferred language | Cloud |
| `6` | **Custom** | An editable prompt for this selection | Cloud after confirmation |

### Settings → Answers

- **Answer length:** Starting in v0.8.1, **Balanced** (default) asks Solve for 2–4 short steps showing the key operation and intermediate result. One step is enough for simple problems. Explain aims for 4–6 sentences with an example, and Brief info uses 1–2 sentences. Choose **Minimal** for just the essential steps or **Detailed** for more context and a check of the solution. Length also applies to custom answers and follow-ups. Translation always requests the full text. Models can vary in length and accuracy.
- **Translate to:** Pick a target language or keep **Default** to use the answer language from **General**. If that setting is **Match screenshot**, the default translation target is English.
- **Custom prompt:** Save optional instructions here, or leave the field empty. Choose **Custom** after selecting an area, edit the instructions, then click **Send prompt** or press <kbd>Ctrl</kbd> + <kbd>Enter</kbd>. Edits in the [prompt window](docs/custom.png) apply to that selection only.

<p align="center">
  <img src="docs/settings.png" width="48%" alt="Settings with a configurable shortcut, language and provider">
  <img src="docs/answers.png" width="48%" alt="Answer length, translation language and a saved custom prompt">
</p>

### Working with an answer

**Window placement.** SSAI checks all four sides of the selection and opens the window flush with an available edge. A wide capture can leave room above or below. The window stays [compact for a short answer](docs/compact.png) and grows as the first response arrives. When it runs out of space, scroll inside the window. If the smallest window cannot fit outside the selection, SSAI uses the corner that covers the least of it.

**Reading an answer.** A progress indicator replaces the task icon while SSAI works. The footer identifies the AI provider or shows **On device** for Windows OCR. For standalone equations, the Text/Math switch occupies that space. Solve highlights the result and separates [each numbered step](docs/steps.png). Wrapped lines and calculations line up under the step text. SSAI asks the model to mark at most one key term, value or conclusion per paragraph or step. Marked phrases appear in **bold** in both Text and Math views.

**Copying.** Select a passage and press <kbd>Ctrl</kbd> + <kbd>C</kbd>, or use **Copy answer** to copy the latest response as plain text without the emphasis markers. The button confirms **Copied** once Windows accepts the text. If the clipboard is busy, click the button again.

**Follow-ups.** Type a [question below an AI answer](docs/question.png) and press <kbd>Enter</kbd> or click the up arrow. [Follow-ups keep the current window size and position](docs/compact-follow-up.png). Scroll up to read earlier messages. Drag the title bar or resize from any edge to take control of the window for this selection. **Stop** ends local streaming. **Retry** (<kbd>Ctrl</kbd> + <kbd>R</kbd>) repeats the current request. A new selection or closing the window clears the conversation.

**Math.** SSAI streams [selectable Unicode](docs/math.png) and lays out standalone fractions, integrals, matrices and radicals when the answer finishes. Use **Text** to select a passage and **Math** to return to the formatted view. Wide or unsupported formulas use the text version. Code and OCR stay literal. Verify important answers and check OCR for misread symbols.

**Tables and charts.** Include the question, row labels, headers, units and any axis labels in your selection. **Solve** asks the model to show which values it used and to check the result before replying. For charts, it asks the model to check the scale and legend. Follow-ups ask the model to recheck the original source. The model can still misread a value or make a calculation error.

**Copying a table.** **Read text** uses word positions to recover rows in aligned numeric tables. When it detects a grid, it separates cells with tabs so you can paste them into a spreadsheet. Consecutive tabs preserve an empty cell. Check merged headers, wrapped rows and symbols before relying on the result. Windows OCR can miss characters, and ambiguous layouts may retain the original OCR reading order.

<p align="center">
  <img src="docs/follow-up.png" width="48%" alt="A follow-up asking why the solution subtracts seven">
  <img src="docs/math-display.png" width="48%" alt="An integral with a fraction and a square root, followed by a two-by-two identity matrix">
</p>

**Tray controls.** Close the window to return to the tray. Click the tray icon to open Settings, or right-click for **Capture area**, **Settings**, and **Quit SSAI**. Running the executable again opens Settings in the existing instance.

## Benchmarks

These measurements cover **v0.7.3** on one Windows 10 PC. The configured app reached a responsive tray in **39.25 ms** at the median. After mouse release, local OCR text appeared in **66.18 ms**. With Groq, the first answer text appeared in **524.73 ms** and the complete answer in **541.28 ms** across four completed requests. **One of five live attempts failed.**

| From → to | Median | Observed range | Samples |
| --- | ---: | ---: | ---: |
| Process launch → responsive tray | 39.25 ms | 34.32–140.97 ms | 21 |
| Mouse release → toolbar | 16.20 ms | 15.99–16.98 ms | 21 |
| Mouse release → complete OCR text | 66.18 ms | 65.88–99.56 ms | 21 |
| Mouse release → first AI text | 524.73 ms | 382.28–533.41 ms | 4 of 5 |
| Mouse release → complete AI answer | 541.28 ms | 399.23–550.08 ms | 4 of 5 |
| **Solve** → first AI text | 508.20 ms | 366.40–516.83 ms | 4 of 5 |

![Five Groq attempts with first text, completion and one error shown individually](benchmarks/groq.svg)

The test selected a **336 × 100 px** equation and invoked the action immediately after the toolbar appeared. Add your own decision time when using the app. Presentation timings include Windows compositor synchronization. Startup used repeated launches with normal OS caches. The median working set at tray readiness was **8.21 MiB**.

These numbers describe one machine, a short prompt and one network session. Four completed streams yielded three literal `x=5` matches after removing spaces. The test measures delivery time; it does not grade the math. OpenRouter was not measured.

**[Full methodology, local chart and reproduction steps](benchmarks/README.md)** · [Every sample](benchmarks/data) · [Summary CSV](benchmarks/summary.csv) · [Rust harness](src/ui/benchmark.rs)

## Privacy and data flow

| Step | What happens |
| --- | --- |
| Capture | SSAI freezes the desktop in memory on demand. The blue overlay is drawn in a separate buffer. Only selected pixels go into the crop. The limit is 3.24 megapixels with a maximum edge of 3,200 px. Solve, Explain and Custom enlarge small selections before encoding a single PNG. |
| Read text | Windows OCR processes the crop on the device using an installed recognition language. This action needs no API key or internet connection. |
| Solve, Explain, Brief info, Translate, Custom | SSAI sends the crop as a PNG with the task and instructions over HTTPS to the selected provider. Only Custom includes your custom instructions. **Save & send** submits a pending request if a key was missing. |
| Image request fails | Some failures offer an editable OCR preview. **Send text only** sends the reviewed text and prompt in a separate request. **Retry image** resends the crop. |
| Follow-up | Each request resends the original crop or the reviewed text, the task, the first response, up to five recent exchanges and the new question to the same provider. Text-only conversations stay text-only. Switching providers requires a new request and does not transfer conversation history. |
| Storage | Windows Credential Manager holds separate `SSAI/OpenRouter` and `SSAI/Groq` entries. `%LOCALAPPDATA%\SSAI\settings.json` contains preferences and the optional saved prompt as plain text. Keep secrets out of that prompt. SSAI keeps the current selection and conversation in memory only. Windows manages the clipboard. |

Avoid capturing secrets or private conversations. Stopping a stream cannot recall an upload. Review [OpenRouter's data policy](https://openrouter.ai/docs/guides/privacy/data-collection) or [Groq's data controls](https://console.groq.com/docs/your-data) before using cloud actions. To delete a saved key, select its provider, click **×** beside the saved-key indicator and save. **Undo** cancels removal before you save. Clearing a typed replacement leaves the saved key in place.

### Free plans and limits

- **OpenRouter** uses the [Free Models Router](https://openrouter.ai/docs/guides/routing/routers/free-models-router) (`openrouter/free`) for images, reviewed text and follow-ups. It selects an available free model with image support when the request includes a crop. The model can change between requests. There is no paid fallback.
- **Groq** uses `qwen/qwen3.8-27b`. Solve and its follow-ups use medium reasoning effort within the same request. This can use more of your free token allowance and delay the first visible text. SSAI relies on your Free plan confirmation and cannot verify billing from a key. A paid organization can incur charges. Check the plan again if the account changes.
- SSAI never switches providers automatically. A **429** can mean a busy model or an account limit. If an OpenRouter model is busy, **Retry** lets the router choose again. If you reach a [free account limit](https://openrouter.ai/docs/api-reference/limits), wait for the limit to reset. The daily allowance resets at 00:00 UTC. For OCR errors, check Windows language packs and crop closer to the text. Protected windows or video may appear blank.

## Build from source

Use stable Rust with the `x86_64-pc-windows-msvc` toolchain, Visual Studio C++ Build Tools and the Windows SDK. The application uses Win32, GDI/GDI+, WinHTTP and Windows Runtime OCR. The release statically links the Visual C++ runtime.

```powershell
git clone https://github.com/atesaltnk/ssai.git
cd ssai
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\scripts\release.ps1
```

The [release script](scripts/release.ps1) remaps build paths and prints the SHA-256 of `target\x86_64-pc-windows-msvc\release\ssai.exe`. For a local build, `cargo build --release --locked` also works. Quit SSAI before replacing a running copy.

Default tests use synthetic images, simulated streams and a loopback HTTP server. The [benchmark instructions](benchmarks/README.md#reproduce-the-measurements) separate offline tests from requests that consume provider quota. Avoid running all ignored tests together.

Run `cargo test --locked installed_recognizer -- --ignored --nocapture` to check the local Windows OCR engine on an equation and a Turkish table. The optional `live_table_math`, `live_fraction_math`, `live_chart_math` and `live_free_vision` tests each send a synthetic image to your selected provider and check the answer. Run one at a time, for example `cargo test --locked live_table_math -- --ignored --nocapture`. These checks consume quota and results can vary by model.

| Source | Responsibility |
| --- | --- |
| [UI](src/ui.rs) · [Panel](src/panel.rs) · [Answer reader](src/ui/reader.rs) · [Drawing](src/paint.rs) | Window lifecycle, global shortcut, tray, DPI-aware layout and rendering |
| [Capture](src/capture.rs) · [OCR](src/ocr.rs) | Desktop buffers, selection geometry and local recognition |
| [AI](src/ai.rs) · [Formatting](src/answer.rs) · [Math layout](src/answer/layout.rs) | PNG encoding, provider requests, conversation context, streamed responses and math |
| [Settings](src/settings.rs) | Preferences and Windows Credential Manager |

The [interface guide](DESIGN.md) documents the layout and assets. All interface previews in this repository use synthetic examples.
