# SSAI desktop interface

Use a compact dark panel for people reading answers alongside other programs. Draw the selection with square corners and a uniform one-pixel blue outline inside its bounds. Omit corner handles and dimensions. Keep the selection visible while the action menu is open.

## Logo

![SSAI logo](docs/logo.png)

The [source artwork](assets/ssai.png) defines the SSAI icon. Preserve the transparent corners, dark `#090D16` tile, silver `#D0D6DF` center and upper arc, and blue `#305395` lower arc.

The Settings title bar pairs a 34-pixel tile with the custom white SSAI lettering. Align the visible mark with the 20-pixel content margin. Show the tile alone at 30 pixels in the capture hint and at native sizes in Windows. Keep the answer title bar free of branding.

## Layout

- Settings uses 520 × 485 at 96 DPI. Scale both views with Windows display settings. Keep all four window corners square. Draw a one-physical-pixel border inside the full client area and omit it when maximized. Suppress Windows frame painting during activation so moving the window or switching focus preserves the dark border. Align the title, form and footer to 20-pixel outer margins. Use 16-pixel insets for the form. The 44-pixel Settings buttons share the available width with a 12-pixel gap. Center each measured label and icon as one unit.
- `src/ui/placement.rs` compares the four free spaces on the selection's monitor, excluding the taskbar. Place the window flush with the roomier side, or center it above or below a wide selection. Keep the touching edge fixed as text arrives. If no side fits, use the smallest window in the corner that covers the least selected area.
- Start [short AI answers](docs/compact.png) at 380 × 236. Allow a 620-pixel reading column including margins when text wraps or a formula needs more space. Measure the first response with the native reader, OCR line metrics or the math layout. Grow to the available height, then scroll. Preserve the reader's manual adjustments and [keep the same bounds for follow-ups](docs/compact-follow-up.png). Choose a fresh position for each new capture.
- Place the task icon and action name in the 60-pixel draggable answer title bar. The right edge holds Windows minimize, maximize/restore and close controls in that order. Use three adjacent 42 × 36 targets with 12-pixel top and right margins. Fill the close target blue on hover. When maximized, extend the targets to the top and right edges of the monitor work area. Restore the original bounds when leaving maximized mode.
- Settings has two tabs. **General** groups shortcut keycaps and the language selector above the provider and credential controls. The language and provider controls share a 232-pixel column. Show the selected provider and answer length in light blue on navy. The native masked edit control accepts new keys; existing credentials appear as a saved-key hint. Show the upload destination and require confirmation of the Free plan for a new Groq key.
- **Answers** groups the three answer lengths, translation target and optional saved prompt. Both tabs share the same draft and save controls. **Custom** opens a separate editor with the destination above the instructions. Keep edits there local to the current selection.
- Use an 18-pixel square checkbox for the Groq Free plan. The whole row toggles the box. Put the keyboard focus outline around the box and center a white check on solid blue when selected. A green shield identifies a saved credential. Clearing a replacement restores the saved-key hint. Offer **Undo** for pending deletions until the user saves.
- Resize answers from all edges and corners down to 340 pixels wide. Reserve 236 pixels of height for AI answers, 182 for offline OCR and 290 for editors and errors. Keep the answer on the window background, with a single divider below the title. Show the destination during a text preview and after a provider switch. Errors retain partial text. The 88 × 34 Retry and 128 × 34 Copy answer buttons align at the lower right with an 8-pixel gap. Cap the answer text width at 680 logical pixels. Keep the painted controls, keyboard focus and native edit fields aligned using the same positions.
- Show a rounded scroll thumb only when text overflows the answer or OCR editor. Keep the track invisible. The 4-pixel thumb widens to 6 pixels on hover and turns light blue during dragging. An 18-pixel hit area stays fixed so text never shifts while streaming.
- Place a 42-pixel follow-up field above the answer buttons. Keep the send arrow disabled while streaming or when the field is empty. A question and its answer stay together in the scrolling transcript. Copy answer targets the most recent response. Keep follow-ups out of local OCR and editable previews.
- Selection toolbar: six 116 × 44 actions, 12 logical pixels from the selected area. Center each icon and label together. Keep the number shortcuts available without displaying them. Try six, three, two and one column in order, favoring a layout that leaves the selected pixels visible. Blend `#63BAFF` at 48/255 opacity over the selection in the display buffer only. Keep the surrounding screen at full brightness. Always source OCR and uploads from the original desktop buffer.
- Show recognized text separately from AI answers. During provider failures, the Windows OCR preview is editable; sending its contents requires an explicit click.

## Color and type

The palette in `src/paint.rs` uses near-black `#0E1015`, grouped rows `#181B22`, inset `#101319`, raised `#242932`, white `#FFFFFF` and secondary text `#B3BDCB`. Use a subtle vertical change in tone on buttons and keycaps. Primary actions use white on blue `#2263DB`. Use light blue `#8ABBFF` for links and focus, green `#7CE2B2` for confirmations and amber `#FFC486` with an icon and recovery instructions for warnings.

Use Segoe UI Semibold for control labels and titles, Regular for guidance and editable text. Set secondary text and controls at 13–14 logical pixels, setting labels at 15 and window titles at 18. Use native DPI conversion for fonts, button bounds, hit testing and icons. Source pixels stay in physical coordinates.

## Button alignment

Use the visible strokes of the icon and label for alignment. `src/paint/controls.rs` caches native measurements at the current display scale. Center the pair horizontally with identical outside margins. Put a spare pixel in the gap between them. Center each part vertically and center a standalone symbol on both axes inside its painted button or row slot. The follow-up arrow uses the blue square inside its larger click target. Keep content stationary through hover and press.

When a stroke and its frame have different pixel parity, try subpixel offsets, then sizes one physical pixel smaller or larger. Avoid edges that disappear when the stroke color changes. The [individual measurements](docs/icon-alignment.md) cover the logos, row icons, buttons, progress ring and window controls. `cargo test --locked native_centering` verifies equal opposite icon margins and horizontal group margins at 100%, 125%, 150%, 175% and 200% Windows scaling. Native text may differ by one physical pixel when the remaining space is odd. The release script runs these checks before building.

## Answer typography

Use 17-pixel Segoe UI Regular for answer text. In [formatted answers](docs/steps.png), use `#E0E5ED` for prose with at least 27 pixels between baselines. Use 21-pixel bold white for short Solve results. Keep a 13-pixel gap between steps. Set numbers in light blue, emphasize short labels before a colon and align wrapped lines with the text after the marker. Use the same blue for follow-up questions.

Use 17-pixel Segoe UI Bold in white for [key phrases](docs/explain.png). Ask for at most one short phrase per paragraph or step. Preserve emphasis in earlier answers when the reader asks a follow-up. Retrying replaces only the latest answer and its emphasis.

`src/ui/reader.rs` loads Windows Rich Edit on demand. Apply formatting to plain Unicode text as it arrives. Keep the emphasis ranges separate from the text used for copying and conversation history. Preserve the selection and scroll position. Use the standard Windows edit control for translations, OCR and editable previews, and as a fallback when Rich Edit is unavailable.

Hide the insertion caret in read-only output. Keep mouse selection, keyboard navigation and copying available. Show the normal Windows caret in editable OCR previews, follow-up questions and other input fields.

`src/answer.rs` converts common math notation in streamed AI responses to Unicode before text reaches the native edit control. Keep selections stable by appending complete expressions. Break longer equations after a colon onto a separate line. Keep code spans, translations, local OCR and editable OCR previews literal. See [the physics example](docs/math.png).

`src/answer/layout.rs` draws [standalone formulas](docs/math-display.png) in the completed answer. Use Rich Edit to measure and draw the formatted paragraphs between formulas. Center the numerator and denominator on their rule, size radicals to the operand, align matrix columns and place integral limits beside the sign. Keep the Unicode text for copying and for expressions that exceed the available width. Place the Text/Math switch at the lower left.

## Feedback

- Mirror the selection icon in the answer title. While a request is active, replace it with a progress ring and describe the task in the empty answer area. Respect the Windows animation preference. Repaint only the 32-pixel icon for animation frames and stop the timer when the answer is hidden or the task ends.
- Show the source provider or **On device** in the footer. Give the Text/Math switch priority in formula views. Keep copy feedback inside the original button bounds. Confirm success only after Windows accepts the plain Unicode text.
- Show keyboard focus rings during keyboard navigation and keep active text fields outlined. Use native tooltips with static labels and relevant shortcuts. Empty-field cues are painted separately from the user's input.

## Assets and verification

[The source tile](assets/ssai.png) retains the supplied 2000 × 2000 RGBA pixels without file metadata. [The logo layout](assets/ssai-logo.svg) references that tile beside the vector lettering. The 827 × 348 export `assets/ssai-logo.png` places the tile in the first 348-pixel square and ends at the last letter. `src/paint.rs` scales this export on demand and caches the two displayed sizes. `docs/logo.png` shows the full logo on the panel background.

`build.rs` embeds `assets/ssai.ico` with 19 sizes from 16 to 256 px. For the [small Windows icons](docs/icons.png) through 48 pixels, enlarge the mark inside the original transparent outline, increase contrast and sharpen at the destination size. The 42 px taskbar image uses the 40 px artwork resampled with Lanczos. At 24, 36 and 42 px the outer edge of the blue arc matches the coverage of the opposite silver edge. Larger sizes and the in-app logo keep the source proportions and colors. `src/ui.rs` supplies separate small and large window icons for the system notification area and the 24-logical-pixel taskbar slot. The executable contains all required artwork.

`src/panel.rs` aligns the Windows caption symbols to whole pixels using the GDI and GDI+ drawing functions in `src/paint.rs`. The interface previews use synthetic test content in `src/ui.rs` and `src/capture.rs`. Review settings and answers at 96, 120, 144 and 192 DPI, plus the maximized view after layout changes. Test Windows icon resources against both light and dark backgrounds.
