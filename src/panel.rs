use crate::{
    ai::Action,
    paint::*,
    settings::{Length, Provider, Settings as Preferences, LANGUAGES},
};
use windows_sys::Win32::Graphics::Gdi::{DT_LEFT, DT_RIGHT, DT_WORDBREAK};

pub const PANEL: R = r(0, 0, 520, 485);
pub const MIN_ANSWER: R = r(0, 0, 340, 290);
pub const TITLE_HEIGHT: i32 = 60;
const CAPTION_LEFT: i32 = PANEL.w - 3 * 46;
const MARGIN: i32 = 20;
const WIDTH: i32 = PANEL.w - 2 * MARGIN;
const INNER: i32 = MARGIN + 16;
const RIGHT: i32 = PANEL.w - INNER;
const LABEL: i32 = INNER + 32;
const PROVIDER_BOX: R = r(RIGHT - 232, 194, 232, 36);
const KEY_BOX: R = r(INNER, 284, RIGHT - INNER, 44);
pub const KEY_FIELD: R = r(KEY_BOX.x + 14, KEY_BOX.y + 11, KEY_BOX.w - 58, 22);
const ANSWER: R = r(MARGIN, 76, WIDTH, 339);
const QUESTION_ROW: i32 = 54;
const STATUS_ROW: i32 = 26;
const MIN_TEXT: i32 = 36;
const TEMPLATE_BOX: R = r(INNER, 234, RIGHT - INNER, 112);
const LENGTH_BOX: R = r(196, 70, 288, 36);
const LANGUAGE_ROW: i32 = 24;
const LANGUAGE_MENU: R = r(
    RIGHT - 232,
    44,
    232,
    12 + LANGUAGE_ROW * LANGUAGES.len() as i32,
);

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Button {
    General,
    Answers,
    ChooseLength(Length),
    Template,
    Prompt,
    SendPrompt,
    Query,
    Send,
    MathMode,
    Close,
    Minimize,
    Maximize,
    Record,
    Language,
    LanguageItem(usize),
    SelectProvider(Provider),
    FreePlan,
    GetKey,
    Key,
    Clear,
    UndoKey,
    Save,
    New,
    Settings,
    Copy,
    Run,
    Text,
    SendText,
    Privacy,
    Return,
}
use Button::*;

impl Button {
    fn base(self, panel: &Panel) -> R {
        match self {
            General => r(116, 12, 68, 36),
            Answers => r(184, 12, 70, 36),
            ChooseLength(length) => r(
                LENGTH_BOX.x + length as i32 * 96,
                LENGTH_BOX.y,
                96,
                LENGTH_BOX.h,
            ),
            Template => TEMPLATE_BOX,
            Prompt => r(MARGIN, 110, WIDTH, ANSWER.y + ANSWER.h - 110),
            SendPrompt => r(362, 431, 138, 34),
            Query => r(MARGIN, 377, 436, 42),
            Send => r(456, 377, 44, 42),
            MathMode => r(MARGIN, 431, 68, 34),
            Minimize | Maximize | Close => {
                // Keep equal top and right insets at rest. At full size the
                // close button reaches the corner of the monitor work area.
                let inset = if panel.maximized.is_some() { 0 } else { 12 };
                let width = (PANEL.w - CAPTION_LEFT - inset) / 3;
                let index = match self {
                    Minimize => 0,
                    Maximize => 1,
                    _ => 2,
                };
                r(
                    CAPTION_LEFT + index * width,
                    inset,
                    width,
                    TITLE_HEIGHT - 2 * inset,
                )
            }
            Record => r(192, 70, RIGHT - 192, 36),
            Language => r(PROVIDER_BOX.x, 126, PROVIDER_BOX.w, 36),
            LanguageItem(i) => r(
                LANGUAGE_MENU.x + 6,
                LANGUAGE_MENU.y + 6 + i as i32 * LANGUAGE_ROW,
                LANGUAGE_MENU.w - 12,
                LANGUAGE_ROW,
            ),
            SelectProvider(provider) => {
                let half = PROVIDER_BOX.w / 2;
                let x = if provider == Provider::Groq {
                    RIGHT - half
                } else {
                    PROVIDER_BOX.x
                };
                r(x, PROVIDER_BOX.y, half, PROVIDER_BOX.h)
            }
            FreePlan => r(MARGIN, 376, WIDTH, 32),
            GetKey => r(RIGHT - 128, 244, 128, 36),
            Key => r(KEY_BOX.x, KEY_BOX.y, KEY_BOX.w - 44, KEY_BOX.h),
            Clear => r(RIGHT - 40, KEY_BOX.y + 4, 36, 36),
            UndoKey => r(RIGHT - 44, KEY_BOX.y + 4, 40, 36),
            Save => r(266, 421, 234, 44),
            New => r(MARGIN, 421, 234, 44),
            Run if panel.preview => r(234, 431, 120, 34),
            Run => r(276, 431, 88, 34),
            Copy => r(372, 431, 128, 34),
            SendText => r(362, 431, 138, 34),
            Settings => r(326, 12, 36, 36),
            Privacy => r(MARGIN, 146, 204, 36),
            Text => ANSWER,
            Return => r(258, 12, 104, 36),
        }
    }

    pub fn is_caption(self) -> bool {
        matches!(self, Minimize | Maximize | Close)
    }
}

pub struct Panel {
    pub dpi: u32,
    pub editing: bool,
    pub answers: bool,
    pub composing: bool,
    pub has_query: bool,
    pub has_history: bool,
    pub math_available: bool,
    pub pretty: bool,
    pub draft: Preferences,
    pub recording: bool,
    pub saved_key: bool,
    pub has_key: bool,
    pub remove_key: bool,
    pub groq_confirmed: bool,
    pub result_provider: Provider,
    pub error: String,
    pub hover: Option<Button>,
    pub focus: Option<Button>,
    pub keyboard_focus: bool,
    pub pressed: Option<Button>,
    pub language_cursor: Option<usize>,
    pub maximized: Option<R>,
    pub resized: Option<R>,
    pub copy_result: Option<bool>,
    pub activity_angle: i32,
    pub action: Option<Action>,
    pub busy: bool,
    pub needs_key: bool,
    pub answer: String,
    pub failure: String,
    pub preview: bool,
    pub text_only: Option<String>,
}

impl Panel {
    pub fn new(draft: Preferences) -> Self {
        Self {
            dpi: 96,
            editing: true,
            answers: false,
            composing: false,
            has_query: false,
            has_history: false,
            math_available: false,
            pretty: false,
            recording: false,
            saved_key: false,
            has_key: false,
            remove_key: false,
            groq_confirmed: false,
            result_provider: draft.provider,
            draft,
            error: String::new(),
            hover: None,
            focus: None,
            keyboard_focus: false,
            pressed: None,
            language_cursor: None,
            maximized: None,
            resized: None,
            copy_result: None,
            activity_angle: 0,
            action: None,
            busy: false,
            needs_key: false,
            answer: String::new(),
            failure: String::new(),
            preview: false,
            text_only: None,
        }
    }

    pub fn reset_focus(&mut self) {
        self.hover = None;
        self.pressed = None;
        self.focus = None;
        self.keyboard_focus = false;
        self.language_cursor = None;
        self.recording = false;
        self.error.clear();
    }

    pub fn buttons(&self) -> Vec<Button> {
        let mut list = if self.editing {
            let mut v = vec![General, Answers];
            if self.answers {
                v.extend(Length::ALL.map(ChooseLength));
                v.extend([Language, Template]);
            } else {
                v.extend([
                    Record,
                    Language,
                    SelectProvider(Provider::OpenRouter),
                    SelectProvider(Provider::Groq),
                    GetKey,
                    Key,
                ]);
                if self.has_key || self.saved_key {
                    v.push(Clear);
                } else if self.remove_key {
                    v.push(UndoKey);
                }
                if self.draft.provider == Provider::Groq {
                    v.push(FreePlan);
                }
            }
            v.extend([New, Save]);
            if self.action.is_some() {
                v.push(Return);
            }
            v
        } else if self.composing {
            vec![Settings, Prompt, SendPrompt]
        } else {
            let mut v = vec![Settings, Run];
            if self.can_ask() {
                v.push(Query);
                if self.has_query && !self.busy {
                    v.push(Send);
                }
            }
            if self.math_available {
                v.push(MathMode);
            }
            if self.preview {
                v.extend([Text, SendText]);
            } else if self.has_output() {
                if !self.answer.is_empty() {
                    v.push(Copy);
                }
                if !self.pretty {
                    v.push(Text);
                }
            } else if self.failure == crate::ai::PRIVACY_MESSAGE {
                v.push(Privacy);
            }
            v
        };
        list.extend([Minimize, Maximize, Close]);
        list
    }

    pub fn can_ask(&self) -> bool {
        !self.editing
            && !self.composing
            && !self.preview
            && self.action.is_some_and(|a| a != Action::Read)
            && self.failure.is_empty()
            && self.draft.provider == self.result_provider
            && (self.busy || !self.answer.is_empty())
    }
    pub fn has_output(&self) -> bool {
        !self.composing && (self.has_history || !self.answer.is_empty())
    }

    pub fn bounds(&self) -> R {
        self.maximized
            .or(self.resized.filter(|_| !self.editing))
            .unwrap_or_else(|| PANEL.scale(self.dpi))
    }

    pub fn minimum(&self) -> R {
        // Leave at least one full line between the title and the footer.
        // Editors and error messages need the extra rows of the standard form.
        if self.editing || self.composing || self.preview || !self.failure.is_empty() {
            return MIN_ANSWER.scale(self.dpi);
        }
        let question = if self.action == Some(Action::Read) {
            0
        } else {
            QUESTION_ROW
        };
        let height = PANEL.h - ANSWER.h + MIN_TEXT + question;
        r(0, 0, MIN_ANSWER.w, height).scale(self.dpi)
    }

    // The title bar spans the window. Center the settings form and keep
    // long answers within a readable column when Windows maximizes the panel.
    fn content(&self) -> R {
        let window = self.bounds();
        let size = if self.editing {
            PANEL.scale(self.dpi)
        } else {
            r(0, 0, window.w.min(px(732, self.dpi)), window.h)
        };
        size.shift((window.w - size.w) / 2, (window.h - size.h) / 2)
    }

    pub fn place(&self, a: R) -> R {
        let area = self.content();
        a.scale(self.dpi).shift(area.x, area.y)
    }

    fn expansion(&self) -> (i32, i32) {
        let area = self.content();
        let normal = PANEL.scale(self.dpi);
        (area.w - normal.w, area.h - normal.h)
    }

    pub fn rect(&self, b: Button) -> R {
        let base = b.base(self);
        if matches!(b, General | Answers) {
            return base.scale(self.dpi);
        }
        if b.is_caption() || matches!(b, Return | Settings) {
            return base
                .scale(self.dpi)
                .shift(self.bounds().w - px(PANEL.w, self.dpi), 0);
        }
        let a = self.place(base);
        let (dx, dy) = self.expansion();
        match b {
            Text => self.answer_rect(),
            Run | Copy | SendText | Send | SendPrompt => a.shift(dx, dy),
            MathMode => a.shift(0, dy),
            Query => r(a.x, a.y + dy, a.w + dx, a.h),
            Prompt => r(a.x, a.y, a.w + dx, a.h + dy),
            _ => a,
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Button> {
        let inside = |b: &Button| self.rect(*b).has(x, y);
        if self.language_cursor.is_some() {
            return (0..LANGUAGES.len()).map(LanguageItem).find(inside);
        }
        if self.editing
            && !self.answers
            && !self.has_key
            && !self.saved_key
            && !self.remove_key
            && self.place(KEY_BOX).has(x, y)
        {
            return Some(Key);
        }
        self.buttons().into_iter().find(inside)
    }

    fn answer_area(&self) -> R {
        let mut a = self.place(ANSWER);
        let (dx, dy) = self.expansion();
        a.w += dx;
        a.h += dy;
        if self.can_ask() {
            a.h -= px(QUESTION_ROW, self.dpi);
        }
        a
    }

    fn show_destination(&self) -> bool {
        self.preview
            || (!self.busy
                && self.action != Some(Action::Read)
                && self.result_provider != self.draft.provider)
    }

    fn show_status(&self) -> bool {
        self.show_destination()
            || (self.busy
                && self.answer.is_empty()
                && (!self.has_history
                    || self.answer_area().h >= px(STATUS_ROW + MIN_TEXT, self.dpi)))
    }

    fn body(&self) -> R {
        let mut a = self.answer_area();
        if self.show_status() && (self.has_output() || self.show_destination()) {
            let row = px(STATUS_ROW, self.dpi);
            a.y += row;
            a.h -= row;
        }
        if !self.failure.is_empty() && self.has_output() {
            a.h -= px(60, self.dpi);
        }
        a
    }

    pub fn answer_rect(&self) -> R {
        let mut a = self.body();
        if self.preview {
            a = a.inset(px(10, self.dpi));
        }
        // Reserve the same gutter while streaming so lines never rewrap
        // just because the first scrollable line arrived.
        a.w -= px(12, self.dpi);
        a
    }

    pub fn scroll_gutter(&self) -> R {
        let text = self.answer_rect();
        r(text.right(), text.y, px(18, self.dpi), text.h)
    }

    pub fn draw(&self, c: &Canvas) {
        c.fill(self.bounds(), BG);
        if self.maximized.is_none() {
            c.frame(self.bounds(), OUTLINE);
        }
        self.titlebar(c);
        if self.editing {
            let label = if self.needs_key {
                "Capture area"
            } else {
                "Save & capture"
            };
            self.button(c, New, Icon::Capture, label);
            if self.answers {
                self.answer_settings(c);
            } else {
                self.settings(c);
            }
        } else if self.composing {
            let area = self.answer_area();
            c.fill(r(area.x, c.p(TITLE_HEIGHT), area.w, 1), LINE);
            c.text(
                r(area.x, area.y, area.w, c.p(22)),
                &format!(
                    "Send {} and prompt to {}",
                    if self.text_only.is_some() {
                        "text"
                    } else {
                        "image"
                    },
                    self.draft.provider.name()
                ),
                14,
                false,
                SUB,
                DT_LEFT,
            );
            self.input_border(c, Prompt);
            if !self.error.is_empty() {
                let a = self.rect(SendPrompt);
                c.text(
                    r(area.x, a.y, a.x - area.x - c.p(8), a.h),
                    &self.error,
                    13,
                    false,
                    WARNING,
                    DT_LEFT,
                );
            } else {
                let send = self.rect(SendPrompt);
                c.note(
                    r(area.x, send.y, send.x - area.x - c.p(8), send.h),
                    "Ctrl + Enter to send",
                    13,
                    MUTED,
                    DT_LEFT,
                );
            }
            self.button(c, SendPrompt, Icon::Send, "Send prompt");
        } else {
            self.result(c);
        }
        if let Some(b) = self.focus.filter(|_| self.keyboard_focus) {
            if !matches!(b, Key | Text | Template | Query | Prompt | Language)
                && self.language_cursor.is_none()
                && self.buttons().contains(&b)
            {
                if b.is_caption() {
                    c.frame(self.rect(b).inset(c.p(3)), BLUE);
                } else if b == FreePlan {
                    c.frame(self.plan_box().inset(-c.p(3)), BLUE);
                } else if b == Send {
                    c.ring(self.send_face().inset(-c.p(2)), 10, BLUE);
                } else {
                    c.ring(self.rect(b).inset(-c.p(2)), 10, BLUE);
                }
            }
        }
        if let Some(index) = self.language_cursor {
            self.languages(c, index);
        }
    }

    pub fn action_mark(&self) -> R {
        self.place(r(MARGIN, 14, 32, 32))
    }

    pub fn logo_rect(&self) -> R {
        let top = px(13, self.dpi);
        let side = px(TITLE_HEIGHT, self.dpi) - 2 * top;
        // Scale the tightly cropped 827 × 348 export from its square tile.
        let width = (side * 827 + 174) / 348;
        r(px(MARGIN - 5, self.dpi), top, width, side)
    }

    pub fn draw_mark(&self, c: &Canvas, a: R) {
        let action = self.action.unwrap_or(Action::Explain);
        c.surface(a, 9, 0x1b304f, 0x152640, 0x2a456a);
        if self.busy {
            c.activity(a, self.activity_angle);
        } else {
            c.button_icon(a, crate::capture::icon(action), c.p(21), BLUE);
        }
    }

    fn titlebar(&self, c: &Canvas) {
        let s = |x, y, w, h| r(x, y, w, h).scale(c.dpi);
        if self.editing {
            c.brand(self.logo_rect(), Brand::Logo);
            c.fill(s(110, 21, 1, 18), OUTLINE);
            for (b, label) in [(General, "General"), (Answers, "Answers")] {
                let a = self.rect(b);
                let active = self.answers == (b == Answers);
                if self.hover == Some(b) {
                    c.round(a, 8, GROUP, None);
                }
                c.button_label(a, label, 14, if active { INK } else { SUB });
                if active {
                    let w = c.label_width(label, 14);
                    c.round(
                        r(a.x + (a.w - w) / 2, a.bottom() - c.p(2), w, c.p(3)),
                        2,
                        BLUE,
                        None,
                    );
                }
            }
            if self.action.is_some() {
                self.button(
                    c,
                    Return,
                    Icon::Back,
                    if self.needs_key { "Back" } else { "Answer" },
                );
            }
        } else {
            let action = self.action.unwrap_or(Action::Explain);
            let mark = self.action_mark();
            self.draw_mark(c, mark);
            let title_x = mark.right() + c.p(10);
            let width = self.rect(Settings).x - title_x;
            let size = if c.label_width(action.label(), 18) + c.p(4) <= width {
                18
            } else {
                16
            };
            c.text(
                r(title_x, 0, width, c.p(TITLE_HEIGHT)),
                action.label(),
                size,
                false,
                INK,
                DT_LEFT,
            );
            self.button(c, Settings, Icon::Settings, "");
        }
        if !self.editing || self.action.is_some() {
            c.fill(
                r(self.rect(Minimize).x - c.p(10), c.p(21), c.p(1), c.p(18)),
                OUTLINE,
            );
        }
        for button in [Minimize, Maximize, Close] {
            let a = self.rect(button);
            let down = self.pressed == Some(button);
            let hot = self.hover == Some(button) || down;
            let fill = match (button, down, hot) {
                (_, _, false) => BG,
                (Close, true, _) => PRIMARY_DOWN,
                (Close, false, _) => PRIMARY,
                (_, true, _) => HOVER,
                _ => RAISED,
            };
            if hot {
                c.fill(a, fill);
            }
            // Draw the straight strokes on physical pixel boundaries, with
            // no font bearings or ClearType color fringes on the symbols.
            let ink = if hot { INK } else { SUB };
            let stroke = c.p(1);
            // Snap both sides together, including the wider maximized targets.
            let centered = |w, h| a.centered(w + (a.w - w) % 2, h + (a.h - h) % 2);
            let outline = |bounds: R| {
                c.fill(bounds, ink);
                c.fill(bounds.inset(stroke), fill);
            };
            match button {
                Minimize => {
                    let bar = centered(c.p(10), stroke);
                    if bar.h == stroke {
                        c.fill(bar, ink);
                    } else {
                        // Split a stroke between the two central pixel rows.
                        c.tint(bar, ink, 144);
                        if bar.h > 2 {
                            c.fill(r(bar.x, bar.y + 1, bar.w, bar.h - 2), ink);
                        }
                    }
                }
                Maximize if self.maximized.is_some() => {
                    let pair = centered(c.p(11), c.p(11));
                    let offset = c.p(3);
                    let back = r(pair.x + offset, pair.y, pair.w - offset, pair.h - offset);
                    outline(back);
                    outline(back.shift(-offset, offset));
                }
                Maximize => outline(centered(c.p(10), c.p(10))),
                Close => c.button_icon(a, Icon::Close, c.p(16), ink),
                _ => unreachable!(),
            }
        }
    }

    fn input_border(&self, c: &Canvas, b: Button) {
        let a = self.rect(b);
        self.field(c, a, b);
    }

    fn field(&self, c: &Canvas, a: R, b: Button) {
        let edge = if self.focus == Some(b) && (b != Language || self.keyboard_focus) {
            c.round(a.inset(-c.p(2)), 12, ACTIVE, None);
            BLUE
        } else if self.hover == Some(b) {
            0x5b6b84
        } else {
            OUTLINE
        };
        c.round(a, 10, INPUT, Some(edge));
    }

    fn choice(&self, c: &Canvas, b: Button, label: &str, selected: bool) {
        let a = self.rect(b);
        if selected || self.hover == Some(b) {
            let area = a.inset(c.p(3));
            if self.pressed == Some(b) {
                c.round(area, 7, ACTIVE, Some(ACTIVE_EDGE));
            } else if selected {
                c.surface(area, 7, 0x223f67, ACTIVE, ACTIVE_EDGE);
            } else {
                c.round(area, 7, RAISED, None);
            }
        }
        c.button_label(a, label, 14, if selected { 0xbedbff } else { SUB });
    }

    pub fn language_index(&self) -> usize {
        if self.answers {
            self.draft.translate_to
        } else {
            self.draft.language
        }
    }

    fn language_name(&self, index: usize) -> String {
        if self.answers && index == 0 {
            format!("Default ({})", LANGUAGES[self.draft.language.max(1)])
        } else {
            language_label(index).into()
        }
    }

    fn answer_settings(&self, c: &Canvas) {
        let s = |x, y, w, h| self.place(r(x, y, w, h));
        c.round(s(MARGIN, TITLE_HEIGHT, WIDTH, 112), 14, GROUP, Some(LINE));
        c.fill(s(LABEL, 116, RIGHT - LABEL, 1), LINE);
        for (y, icon, label) in [
            (70, Icon::Length, "Answer length"),
            (126, Icon::Globe, "Translate to"),
        ] {
            c.button_icon(s(INNER, y, 20, 36), icon, c.p(20), BLUE);
            c.text(s(LABEL, y, 124, 36), label, 15, false, INK, DT_LEFT);
        }
        c.round(self.place(LENGTH_BOX), 9, INPUT, Some(LINE));
        for option in Length::ALL {
            self.choice(
                c,
                ChooseLength(option),
                option.label(),
                self.draft.length == option,
            );
        }
        self.language_field(c);
        c.round(s(MARGIN, 184, WIDTH, 178), 14, GROUP, Some(LINE));
        c.button_icon(s(INNER, 190, 20, 38), Icon::Pencil, c.p(20), BLUE);
        c.text(
            s(LABEL, 190, 150, 38),
            "Custom prompt",
            15,
            false,
            INK,
            DT_LEFT,
        );
        c.note(
            s(224, 190, 260, 38),
            "Optional · saved locally",
            13,
            SUB,
            DT_RIGHT,
        );
        self.input_border(c, Template);
        let note = if !self.error.is_empty() {
            &self.error
        } else if self.remove_key && !self.has_key {
            "Saving removes your key. Go to General to undo."
        } else if self.needs_key {
            "Open General to add your provider key."
        } else {
            "You can edit this prompt before sending each selection."
        };
        let error = !self.error.is_empty() || self.needs_key || (self.remove_key && !self.has_key);
        c.button_icon(
            s(MARGIN, 371, 18, 38),
            if error { Icon::Alert } else { Icon::Info },
            c.p(18),
            if error { WARNING } else { MUTED },
        );
        c.note(
            s(MARGIN + 26, 371, WIDTH - 26, 38),
            note,
            14,
            if error { WARNING } else { SUB },
            DT_LEFT,
        );
        self.save_button(c);
    }

    fn language_field(&self, c: &Canvas) {
        let language = self.rect(Language);
        self.input_border(c, Language);
        c.text(
            r(
                language.x + c.p(14),
                language.y,
                language.w - c.p(52),
                language.h,
            ),
            &self.language_name(self.language_index()),
            14,
            false,
            INK,
            DT_LEFT,
        );
        c.button_icon(
            r(language.right() - c.p(40), language.y, c.p(40), language.h),
            Icon::Chevron,
            c.p(16),
            SUB,
        );
    }

    fn settings(&self, c: &Canvas) {
        let s = |x, y, w, h| self.place(r(x, y, w, h));
        c.round(s(MARGIN, TITLE_HEIGHT, WIDTH, 112), 14, GROUP, Some(LINE));
        c.round(s(MARGIN, 184, WIDTH, 160), 14, GROUP, Some(LINE));
        for y in [116, 240] {
            c.fill(s(LABEL, y, RIGHT - LABEL, 1), LINE);
        }
        for (control, icon, label) in [
            (Record, Icon::Keyboard, "Shortcut"),
            (Language, Icon::Globe, "Answer language"),
            (
                SelectProvider(Provider::OpenRouter),
                Icon::Layers,
                "AI provider",
            ),
            (GetKey, Icon::Key, "API key"),
        ] {
            let row = self.rect(control);
            let column = r(self.content().x + c.p(INNER), row.y, c.p(20), row.h);
            c.button_icon(column, icon, c.p(20), BLUE);
            let left = self.content().x + c.p(LABEL);
            c.text(
                r(left, row.y, row.x - left - c.p(8), row.h),
                label,
                15,
                false,
                INK,
                DT_LEFT,
            );
        }
        self.shortcut(c);
        self.language_field(c);

        // A single segmented control keeps both destinations in view.
        let provider = self.draft.provider;
        c.round(self.place(PROVIDER_BOX), 9, INPUT, Some(LINE));
        for option in [Provider::OpenRouter, Provider::Groq] {
            self.choice(c, SelectProvider(option), option.name(), provider == option);
        }

        let link = self.rect(GetKey);
        if self.hover == Some(GetKey) || self.pressed == Some(GetKey) {
            c.round(link, 9, ACTIVE, None);
        }
        c.action_group(link, (Icon::Arrow, c.p(16), BLUE), "Get a free key", BLUE);
        let field = self.place(KEY_BOX);
        self.field(c, field, Key);
        if !self.has_key && self.focus != Some(Key) {
            let mut label = r(field.x + c.p(14), field.y, field.w - c.p(62), field.h);
            let hint = if self.saved_key {
                c.button_icon(
                    r(label.x, field.y, c.p(18), field.h),
                    Icon::Shield,
                    c.p(18),
                    SUCCESS,
                );
                label.x += c.p(26);
                label.w -= c.p(26);
                "Key saved in Windows"
            } else if self.remove_key {
                "Key marked for removal"
            } else {
                "Paste your API key"
            };
            c.note(
                label,
                hint,
                14,
                if self.saved_key { PROSE } else { SUB },
                DT_LEFT,
            );
        }
        if self.has_key || self.saved_key {
            self.button(c, Clear, Icon::Close, "");
        } else if self.remove_key {
            let target = self.rect(UndoKey);
            if self.hover == Some(UndoKey) {
                c.round(target, 7, ACTIVE, None);
            }
            c.button_label(target, "Undo", 13, BLUE);
        }
        self.guidance(c);
        self.save_button(c);
    }
    fn save_button(&self, c: &Canvas) {
        let save = if self.needs_key {
            "Save & send"
        } else if self.action.is_some() {
            "Save & return"
        } else {
            "Save & close"
        };
        self.button(c, Save, Icon::Check, save);
    }

    fn shortcut(&self, c: &Canvas) {
        let area = self.rect(Record);
        if self.recording {
            c.text(area, "Press a shortcut…", 14, true, BLUE, DT_RIGHT);
            return;
        }
        let hot = self.hover == Some(Record) || self.pressed == Some(Record);
        let mut end = area.right();
        for name in self.draft.shortcut.label().rsplit(" + ") {
            let width = (c.label_width(name, 12) + c.p(20)).max(c.p(32));
            let key = r(end - width, area.y, width, area.h).centered(width, c.p(28));
            c.keycap(key, name, hot);
            end = key.x - c.p(6);
        }
    }

    fn plan_box(&self) -> R {
        let row = self.rect(FreePlan);
        let size = px(18, self.dpi);
        r(row.x, row.y + (row.h - size) / 2, size, size)
    }

    fn guidance(&self, c: &Canvas) {
        let provider = self.draft.provider;
        let warning = !self.error.is_empty() || (self.remove_key && !self.has_key);
        let (line, color) = if !self.error.is_empty() {
            (self.error.as_str(), INK)
        } else if self.remove_key && !self.has_key {
            ("Save to remove this key from Windows.", INK)
        } else if self.recording {
            ("Use Ctrl, Alt, Win or an F-key. Esc cancels.", SUB)
        } else if self.needs_key {
            match provider {
                Provider::Groq => ("Save & send uploads this selection to Groq.", BLUE),
                Provider::OpenRouter => ("Save & send uploads this selection to OpenRouter.", BLUE),
            }
        } else if self.saved_key && !self.has_key && self.focus == Some(Key) {
            ("Leave blank to keep this key.", SUB)
        } else {
            match provider {
                Provider::Groq => (
                    "Groq receives your selection. Paid keys incur charges.",
                    SUB,
                ),
                Provider::OpenRouter => (
                    "OpenRouter receives your selection. Free limits apply.",
                    SUB,
                ),
            }
        };
        let row = |y| self.place(r(MARGIN, y, WIDTH, 26));
        let symbol = |a: R| r(a.x, a.y, c.p(18), a.h);
        let label = |a: R| r(a.x + c.p(26), a.y, a.w - c.p(26), a.h);
        let note = row(353);
        c.button_icon(
            symbol(note),
            if warning { Icon::Alert } else { Icon::Info },
            c.p(18),
            if warning { WARNING } else { MUTED },
        );
        c.note(
            label(note),
            line,
            14,
            if warning { WARNING } else { color },
            DT_LEFT,
        );
        if provider == Provider::Groq {
            let on = self.groq_confirmed;
            let hot = self.hover == Some(FreePlan);
            let down = self.pressed == Some(FreePlan);
            let plan = self.rect(FreePlan);
            let check = self.plan_box();
            if on {
                c.fill(check, primary_color(hot, down));
                c.button_icon(check, Icon::Check, c.p(14), INK);
            } else {
                let fill = if down {
                    ACTIVE
                } else if hot {
                    RAISED
                } else {
                    INPUT
                };
                c.fill(check, fill);
                c.frame(check, if hot || down { BLUE } else { SUB });
            }
            c.text(
                label(plan),
                "I’m using the Groq Free plan.",
                14,
                false,
                INK,
                DT_LEFT,
            );
        } else {
            let hint = if self.saved_key || self.remove_key {
                "Read text works offline."
            } else {
                "Windows stores your key. Read text works offline."
            };
            let help = row(379);
            c.button_icon(symbol(help), Icon::Read, c.p(18), MUTED);
            c.note(label(help), hint, 14, SUB, DT_LEFT);
        }
    }

    fn languages(&self, c: &Canvas, cursor: usize) {
        let menu = self.place(LANGUAGE_MENU);
        c.shadow(menu, 14);
        c.round(menu, 14, GROUP, Some(OUTLINE));
        for i in 0..LANGUAGES.len() {
            let a = self.rect(LanguageItem(i));
            if i == cursor {
                c.round(a, 7, ACTIVE, None);
            }
            if i == self.language_index() {
                c.button_icon(r(a.x, a.y, c.p(32), a.h), Icon::Check, c.p(16), BLUE);
            }
            c.text(
                r(a.x + c.p(32), a.y, a.w - c.p(42), a.h),
                &self.language_name(i),
                14,
                false,
                INK,
                DT_LEFT,
            );
        }
    }

    fn result_status(&self, action: Action) -> &'static str {
        let target = self.draft.provider;
        if self.preview {
            match target {
                Provider::OpenRouter => "Review text before sending to OpenRouter.",
                Provider::Groq => "Review text before sending to Groq.",
            }
        } else if self.busy && self.has_history && self.answer.is_empty() {
            "Answering follow-up…"
        } else if self.busy && self.text_only.is_some() && self.answer.is_empty() {
            "Sending text only…"
        } else if self.busy && self.answer.is_empty() {
            match action {
                Action::Read => "Reading text on this device…",
                Action::Solve => "Solving the problem…",
                Action::Explain => "Preparing an explanation…",
                Action::Brief => "Finding the main points…",
                Action::Translate => "Translating the selection…",
                Action::Custom => "Working on your request…",
            }
        } else if action != Action::Read && target != self.result_provider {
            match (target, self.text_only.is_some()) {
                (Provider::Groq, false) => "Retry will send this image to Groq.",
                (Provider::Groq, true) => "Retry will send the text to Groq.",
                (Provider::OpenRouter, false) => "Retry will send this image to OpenRouter.",
                (Provider::OpenRouter, true) => "Retry will send the text to OpenRouter.",
            }
        } else {
            ""
        }
    }

    fn result(&self, c: &Canvas) {
        let action = self.action.unwrap_or(Action::Explain);
        let area = self.answer_area();
        let body = self.body();
        c.fill(r(area.x, c.p(TITLE_HEIGHT), area.w, 1), LINE);
        if self.show_status() {
            let waiting = self.busy && !self.has_history;
            c.note(
                r(area.x, area.y, area.w, c.p(if waiting { 36 } else { 20 })),
                self.result_status(action),
                if waiting { 16 } else { 14 },
                if waiting { PROSE } else { SUB },
                DT_LEFT,
            );
        }
        if self.preview {
            self.field(c, body, Text);
        }
        if !self.failure.is_empty() {
            let top = if !self.has_output() {
                body.y
            } else {
                body.bottom() + c.p(8)
            };
            let message = r(body.x, top, body.w, area.bottom() - top + c.p(8));
            let icon = r(message.x, message.y + c.p(1), c.p(18), c.p(18));
            c.button_icon(icon, Icon::Alert, c.p(18), WARNING);
            let text = r(
                message.x + c.p(26),
                message.y,
                message.w - c.p(26),
                message.h,
            );
            c.draw_text(
                text,
                &self.failure,
                Font::regular(14, c.dpi),
                PROSE,
                DT_WORDBREAK,
            );
        }
        if self.failure == crate::ai::PRIVACY_MESSAGE && !self.has_output() {
            self.button(c, Privacy, Icon::Arrow, "Open privacy settings");
        }
        if self.can_ask() {
            let input = self.rect(Query);
            let send = self.rect(Send);
            let box_rect = r(input.x, input.y, send.right() - input.x, input.h);
            self.field(c, box_rect, Query);
            if !self.has_query && self.focus != Some(Query) {
                c.note(
                    r(input.x + c.p(12), input.y, input.w - c.p(18), input.h),
                    "Ask a follow-up…",
                    15,
                    MUTED,
                    DT_LEFT,
                );
            }
            let enabled = self.has_query && !self.busy;
            let face = self.send_face();
            if enabled {
                c.button_face(
                    face,
                    8,
                    true,
                    self.hover == Some(Send),
                    self.pressed == Some(Send),
                );
            } else {
                c.round(face, 8, RAISED, None);
            }
            // Equal physical insets keep the arrow shaft on the square's
            // axis even when fractional scaling gives it an odd width.
            c.button_icon(
                face,
                Icon::Send,
                face.w - 2 * c.p(6),
                if enabled { INK } else { MUTED },
            );
        }
        if self.math_available {
            let a = self.rect(MathMode);
            c.round(
                a,
                8,
                if self.hover == Some(MathMode) {
                    ACTIVE
                } else {
                    GROUP
                },
                Some(LINE),
            );
            c.button_label(a, if self.pretty { "Text" } else { "Math" }, 14, BLUE);
        } else if !self.preview {
            let run = self.rect(Run);
            let (icon, source) = if action == Action::Read {
                (Icon::Shield, "On device")
            } else {
                (Icon::Cloud, self.result_provider.name())
            };
            let room = run.x - area.x - c.p(8);
            let size = if room < c.p(80) { 12 } else { 13 };
            let w = c.note_width(source, size) + 1;
            let dx = if room >= w + c.p(24) {
                c.button_icon(r(area.x, run.y, c.p(18), run.h), icon, c.p(18), MUTED);
                c.p(24)
            } else {
                0
            };
            c.note(
                r(area.x + dx, run.y, room - dx, run.h),
                source,
                size,
                MUTED,
                DT_LEFT,
            );
        }
        if self.busy {
            self.button(c, Run, Icon::Stop, "Stop");
        } else {
            self.button(
                c,
                Run,
                Icon::Retry,
                if self.preview { "Retry image" } else { "Retry" },
            );
        }
        if self.preview {
            self.button(c, SendText, Icon::Arrow, "Send text only");
        } else if let Some(success) = self.copy_result {
            let a = self.rect(Copy);
            if success {
                c.surface(a, 8, 0x193a34, 0x112e29, 0x2e5f51);
                c.action(a, Icon::Check, "Copied", SUCCESS);
            } else {
                c.round(a, 8, GROUP, Some(OUTLINE));
                c.action(a, Icon::Alert, "Copy failed", WARNING);
            }
        } else {
            self.button(
                c,
                Copy,
                Icon::Copy,
                if action == Action::Read {
                    "Copy text"
                } else {
                    "Copy answer"
                },
            );
        }
    }

    fn send_face(&self) -> R {
        // The hit area extends into the input. Keep equal padding along the
        // three outside edges, including when scaling rounds the row height.
        let target = self.rect(Send);
        let inset = px(5, self.dpi);
        let side = target.h - 2 * inset;
        r(target.right() - inset - side, target.y + inset, side, side)
    }

    fn button(&self, c: &Canvas, b: Button, icon: Icon, label: &str) {
        let a = self.rect(b);
        let hot = self.hover == Some(b);
        let pressed = hot && self.pressed == Some(b);
        let primary = matches!(b, Save | Copy | SendText | SendPrompt);
        let small = matches!(b, Settings | Clear | Return);
        let radius = if self.editing { 10 } else { 8 };
        let ink = if b == Copy && self.answer.is_empty() {
            c.round(a, radius, GROUP, Some(LINE));
            MUTED
        } else if small {
            if hot {
                c.round(a, radius, if pressed { ACTIVE } else { RAISED }, None);
            }
            if hot {
                INK
            } else {
                SUB
            }
        } else {
            c.button_face(a, radius, primary, hot, pressed);
            if primary {
                INK
            } else {
                PROSE
            }
        };
        if label.is_empty() {
            c.button_icon(a, icon, c.p(if b == Clear { 16 } else { 20 }), ink);
        } else {
            c.action(a, icon, label, ink);
        }
    }
}

fn primary_color(hot: bool, pressed: bool) -> u32 {
    if pressed {
        PRIMARY_DOWN
    } else if hot {
        PRIMARY_HOVER
    } else {
        PRIMARY
    }
}

fn language_label(i: usize) -> &'static str {
    if i == 0 {
        "Match screenshot"
    } else {
        LANGUAGES[i]
    }
}

#[cfg(test)]
pub(crate) mod centering;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_providers_distinguishes_source_and_retry_destination() {
        let mut panel = Panel::new(Default::default());
        panel.draft.provider = Provider::Groq;
        assert_eq!(panel.result_provider, Provider::OpenRouter);
        assert!(panel.result_status(Action::Solve).contains("image to Groq"));
        panel.text_only = Some("Sample".into());
        assert!(panel.result_status(Action::Solve).contains("text to Groq"));
        panel.preview = true;
        assert!(panel.result_status(Action::Solve).contains("to Groq"));
        panel.preview = false;
        panel.text_only = None;
        assert!(panel.result_status(Action::Read).is_empty());
    }

    #[test]
    fn answer_controls_fit_and_local_ocr_has_no_send_action() {
        let mut panel = Panel::new(Default::default());
        panel.action = Some(Action::Custom);
        panel.answer = "Answer".into();
        panel.has_query = true;
        panel.math_available = true;
        for dpi in [96, 120, 144, 192] {
            panel.dpi = dpi;
            panel.editing = true;
            panel.answers = true;
            for b in [
                General,
                Answers,
                Template,
                Language,
                ChooseLength(Length::Minimal),
                ChooseLength(Length::Balanced),
                ChooseLength(Length::Detailed),
            ] {
                let a = panel.rect(b);
                assert_eq!(panel.hit(a.x + 1, a.y + 1), Some(b));
            }
            panel.editing = false;
            for size in [MIN_ANSWER, PANEL, r(0, 0, 1100, 760)] {
                panel.resized = Some(size.scale(dpi));
                panel.composing = true;
                let area = panel.rect(Prompt);
                assert!(area.h >= px(110, dpi) - 1 && area.bottom() < panel.rect(SendPrompt).y);
                assert_eq!(panel.hit(area.x + 5, area.y + 5), Some(Prompt));
                panel.composing = false;
                assert!(panel.answer_rect().bottom() < panel.rect(Query).y);
                assert_eq!(panel.rect(Query).right(), panel.rect(Send).x);
                assert_eq!(panel.rect(Send).right(), panel.rect(Copy).right());
                assert!(panel.rect(Send).bottom() < panel.rect(Run).y);
                assert!(panel.rect(MathMode).right() < panel.rect(Run).x);
                for b in [Query, Send, MathMode, Copy, Run] {
                    let a = panel.rect(b);
                    assert_eq!(panel.hit(a.x + a.w / 2, a.y + a.h / 2), Some(b));
                }
            }
        }
        panel.busy = true;
        assert!(panel.buttons().contains(&Query));
        assert!(!panel.buttons().contains(&Send));
        panel.busy = false;
        panel.action = Some(Action::Read);
        assert!(!panel.can_ask());
        panel.action = Some(Action::Translate);
        assert!(panel.can_ask());
        panel.preview = true;
        assert!(!panel.can_ask());
        panel.preview = false;
        panel.draft.provider = Provider::Groq;
        assert!(!panel.can_ask());
    }

    #[test]
    fn title_controls_and_menu_follow_display_scale() {
        let mut panel = Panel::new(Default::default());
        for dpi in [96, 120, 144, 192] {
            panel.dpi = dpi;
            for (x, b) in [(403, Minimize), (445, Maximize), (487, Close)] {
                assert_eq!(panel.hit(px(x, dpi), px(29, dpi)), Some(b));
            }
            assert_eq!(panel.hit(px(511, dpi), px(29, dpi)), None);
            assert_eq!(panel.hit(px(487, dpi), px(10, dpi)), None);
            assert_eq!(panel.hit(px(26, dpi), px(29, dpi)), None);
            panel.language_cursor = Some(0);
            for i in 0..LANGUAGES.len() {
                let row = panel.rect(LanguageItem(i));
                assert_eq!(panel.hit(row.x + 1, row.y + 2), Some(LanguageItem(i)));
            }
            assert_eq!(panel.hit(px(45, dpi), px(29, dpi)), None);
            panel.language_cursor = None;
        }
    }

    #[test]
    fn every_button_tracks_its_visible_position_in_both_window_sizes() {
        let mut panel = Panel::new(Default::default());
        panel.action = Some(Action::Explain);
        panel.answer = "Reply".into();
        panel.saved_key = true;
        panel.draft.provider = Provider::Groq;
        for dpi in [96, 120, 144, 192] {
            panel.dpi = dpi;
            for size in [
                None,
                Some(MIN_ANSWER),
                Some(r(0, 0, 613, 378)),
                Some(r(0, 0, 1280, 720)),
            ] {
                panel.maximized = size.filter(|a| a.w == 1280).map(|a| a.scale(dpi));
                panel.resized = size.map(|a| a.scale(dpi));
                for (editing, preview) in [(true, false), (false, false), (false, true)] {
                    panel.editing = editing;
                    panel.preview = preview;
                    panel.failure = if preview {
                        "Sample error".into()
                    } else {
                        String::new()
                    };
                    let bounds = panel.bounds();
                    let buttons = panel.buttons();
                    for &button in &buttons {
                        let a = panel.rect(button);
                        assert_eq!(a.inside(bounds), a, "{button:?}");
                        assert_eq!(panel.hit(a.x + a.w / 2, a.y + a.h / 2), Some(button));
                        for &other in buttons.iter().filter(|&&b| b != button) {
                            let b = panel.rect(other);
                            assert!(
                                a.right() <= b.x
                                    || b.right() <= a.x
                                    || a.bottom() <= b.y
                                    || b.bottom() <= a.y,
                                "{button:?} overlaps {other:?}"
                            );
                        }
                    }
                    let close = panel.rect(Close);
                    let inset = if panel.maximized.is_some() {
                        0
                    } else {
                        px(12, dpi)
                    };
                    assert_eq!(close.y, inset);
                    assert_eq!(bounds.right() - close.right(), inset);
                    assert_eq!(panel.rect(Maximize).right(), close.x);
                    assert_eq!(panel.rect(Minimize).right(), panel.rect(Maximize).x);
                    let left = panel.rect(if editing { New } else { Run });
                    let right = panel.rect(if editing {
                        Save
                    } else if preview {
                        SendText
                    } else {
                        Copy
                    });
                    assert_eq!((left.y, left.h), (right.y, right.h));
                    assert_eq!(right.right(), panel.content().right() - px(MARGIN, dpi));
                    if editing {
                        assert!((left.w - right.w).abs() <= 1);
                        assert_eq!(left.x, panel.content().x + px(MARGIN, dpi));
                        let input = panel.place(KEY_FIELD);
                        assert_eq!(panel.hit(input.x, input.y), Some(Key));
                        let provider = panel.rect(SelectProvider(Provider::Groq));
                        assert_eq!(provider.right(), panel.rect(Language).right());
                        assert_eq!(provider.right(), panel.place(KEY_BOX).right());
                        assert_eq!(provider.right(), panel.rect(Record).right());
                    } else {
                        assert!(!buttons.contains(&New));
                        assert_eq!(right.x - left.right(), px(8, dpi));
                        assert!(panel.answer_rect().h >= px(36, dpi));
                        assert!(panel.answer_rect().w <= px(680, dpi));
                        assert!(panel.answer_rect().bottom() < left.y);
                    }
                }
            }
        }
    }
}
