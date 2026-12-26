#![windows_subsystem = "windows"]

mod ai;
mod answer;
mod capture;
mod ocr;
mod paint;
mod panel;
mod settings;
mod ui;

fn main() {
    ui::run();
}
