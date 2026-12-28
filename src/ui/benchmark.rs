//! Opt-in Windows measurements. Run each test in its own release test process.
//! No real desktop pixels, response bodies or local identifiers go into the CSVs.
use super::*;
use std::{
    fs::{self, File},
    io::Write,
    os::windows::io::AsRawHandle,
    process::Command,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
    Threading::WaitForInputIdle,
};

fn output(name: &str, header: &str) -> File {
    if cfg!(debug_assertions) {
        panic!("Use cargo test --release");
    }
    fs::create_dir_all("target/measurements").unwrap();
    let mut file = File::create(format!("target/measurements/{name}.csv")).unwrap();
    writeln!(file, "run,{header}").unwrap();
    file
}

#[test]
#[ignore = "Launches and quits the configured release executable 21 times"]
fn startup() {
    let path = std::env::current_exe().unwrap();
    let exe = path.parent().unwrap().parent().unwrap().join("ssai.exe");
    let bytes = exe.metadata().expect("Build the release first").len();
    let mut out = output(
        "startup",
        "ready_us,working_set_bytes,private_bytes,exe_bytes",
    );
    for run in 1..=21 {
        unsafe {
            assert!(FindWindowW(CLASS, TITLE).is_null(), "Quit SSAI first");
            let mut command = Command::new(&exe);
            let start = Instant::now();
            let mut child = command.spawn().unwrap();
            let handle = child.as_raw_handle();
            let idle = WaitForInputIdle(handle, 10_000);
            // WaitForInputIdle alone can return as soon as a helper thread
            // idles, before the main window or its tray icon exists.
            let (panel, thread, tray) = loop {
                let panel = FindWindowW(CLASS, TITLE);
                let mut pid = 0;
                let thread = GetWindowThreadProcessId(panel, &mut pid);
                let expired = start.elapsed() > Duration::from_secs(10);
                if thread != 0 && pid == child.id() {
                    let icon = NOTIFYICONIDENTIFIER {
                        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
                        hWnd: panel,
                        uID: 1,
                        ..Default::default()
                    };
                    let tray = Shell_NotifyIconGetRect(&icon, &mut RECT::default()) >= 0;
                    if tray || expired || IsWindowVisible(panel) != 0 {
                        break (panel, thread, tray);
                    }
                } else if expired || child.try_wait().unwrap().is_some() {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("Could not identify the new SSAI window");
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            let ping =
                SendMessageTimeoutW(panel, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 2000, null_mut());
            let ready = start.elapsed().as_micros();
            let hidden = IsWindowVisible(panel) == 0;
            let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
            let ok = K32GetProcessMemoryInfo(
                handle,
                (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            );
            // WM_QUIT unwinds the real message loop and removes the tray icon.
            if PostThreadMessageW(thread, WM_QUIT, 0, 0) == 0
                || windows_sys::Win32::System::Threading::WaitForSingleObject(handle, 5000) != 0
            {
                let _ = child.kill();
            }
            assert!(child.wait().unwrap().success());
            assert!(idle == 0 && ping != 0 && ok != 0);
            assert!(hidden, "Configure a key and an available shortcut first");
            assert!(tray, "The shell did not confirm the tray icon");
            writeln!(
                out,
                "{run},{ready},{},{},{bytes}",
                mem.WorkingSetSize, mem.PrivateUsage
            )
            .unwrap();
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

// Submit GDI work and wait for the compositor. This is a presentation proxy,
// not a measurement of a monitor's scanout or physical pixel response.
unsafe fn present(window: HWND) {
    assert_ne!(IsWindowVisible(window), 0);
    UpdateWindow(window);
    assert_ne!(GdiFlush(), 0);
    assert_eq!(DwmFlush(), 0);
}

#[test]
#[ignore = "Shows native windows and uses the installed Windows OCR pack"]
fn read_text() {
    unsafe { selections(false, 21) }
}

#[test]
#[ignore = "Requires explicit Groq Free opt-in and makes up to five live requests"]
fn solve() {
    assert_eq!(
        std::env::var("SSAI_BENCH_GROQ").as_deref(),
        Ok("FREE"),
        "Confirm the Groq Free plan before enabling this benchmark"
    );
    assert_eq!(Settings::load().provider, Provider::Groq);
    assert!(!settings::key(Provider::Groq).unwrap().is_empty());
    let count = std::env::var("SSAI_BENCH_RUNS")
        .map(|s| s.parse::<usize>().expect("Use an integer from 1 to 5"))
        .unwrap_or(5);
    assert!((1..=5).contains(&count));
    unsafe { selections(true, count) }
}

// Drop the windows before thread-local destruction, including on test failure.
// DestroyWindow calls the window procedure, which can still access APP.
struct Session(usize);
impl Drop for Session {
    fn drop(&mut self) {
        let app = APP.with(|slot| slot.borrow_mut().take());
        drop(app);
        unsafe { GdiplusShutdown(self.0) };
    }
}

unsafe fn selections(live: bool, count: usize) {
    assert!(FindWindowW(CLASS, TITLE).is_null(), "Quit SSAI first");
    let mut out = output(
        if live { "solve" } else { "ocr" },
        "menu_us,action_us,panel_us,first_us,complete_us,characters,contains_expected,status",
    );
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let mut token = 0;
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
    let _session = Session(token);
    let mut app = App::create().unwrap();
    app.settings.language = 1; // English, in memory only
    app.view = Panel::new(app.settings.clone());
    let (overlay, panel) = (app.overlay, app.panel);
    // No tray registration or hotkey. Never enter start_capture / Screen::grab.
    APP.with(|slot| *slot.borrow_mut() = Some(app));
    let mut failures = 0;
    for run in 1..=count {
        let dc = GetDC(null_mut());
        let screen = Screen::fixture(dc);
        ReleaseDC(null_mut(), dc);
        state(|a| {
            a.hide();
            a.screen = Some(screen);
        })
        .unwrap();
        SetWindowPos(overlay, HWND_TOPMOST, 0, 0, 620, 288, SWP_SHOWWINDOW);
        SendMessageW(overlay, WM_LBUTTONDOWN, 0, (47 << 16) | 142);
        SendMessageW(overlay, WM_MOUSEMOVE, 0, (147 << 16) | 478);
        present(overlay);
        let start = Instant::now();
        let us = || start.elapsed().as_micros();
        SendMessageW(overlay, WM_LBUTTONUP, 0, (147 << 16) | 478);
        present(overlay);
        let menu = us();
        let action = us();
        assert!(state(|a| a.keyboard(if live { 0x31 } else { 0x34 })).unwrap());
        let text = state(|a| a.text).unwrap();
        present(panel);
        let opened = us();
        let mut first = None;
        let mut msg = MSG::default();
        let (done, status) = loop {
            let (busy, failed) =
                state(|a| (a.view.busy, a.view.preview || !a.view.failure.is_empty())).unwrap();
            if failed {
                break (us(), "error");
            }
            let pretty = state(|a| a.view.pretty).unwrap();
            let visible =
                (pretty || IsWindowVisible(text) != 0) && !field_text(text).trim().is_empty();
            if visible && (first.is_none() || !busy) {
                UpdateWindow(panel);
                present(if pretty { panel } else { text });
                let elapsed = us();
                first.get_or_insert(elapsed);
                if !busy {
                    break (elapsed, "ok");
                }
            }
            if !busy || start.elapsed() > Duration::from_secs(120) {
                break (us(), "incomplete");
            }
            // Only dispatch worker notifications, never interactive commands.
            // Avoid a blocking GetMessage if the network worker stops responding.
            if PeekMessageW(&mut msg, panel, REPLY, REPLY, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
                UpdateWindow(panel);
                UpdateWindow(text);
            } else {
                MsgWaitForMultipleObjectsEx(0, null(), 100, QS_POSTMESSAGE, 0);
            }
        };
        let answer = field_text(text);
        let check = answer
            .replace(' ', "")
            .contains(if live { "x=5" } else { "32" });
        let chars = answer.chars().count();
        let first = first.map(|n| n.to_string()).unwrap_or_default();
        writeln!(
            out,
            "{run},{menu},{action},{opened},{first},{done},{chars},{check},{status}"
        )
        .unwrap();
        if status != "ok" {
            failures += 1;
            if state(|a| a.view.failure.contains("429")).unwrap() {
                eprintln!("Rate limited at sample {run}; stopping this batch.");
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(if live { 2000 } else { 250 }));
    }
    assert_eq!(failures, 0, "See results in target/measurements");
}
