//! Convert common model math to selectable text. Only incomplete markup waits
//! for another token. Keep layout separate from the text used by Copy answer.
pub mod layout;

use std::ops::Range;

pub const LEADING: i32 = 27;
pub const BLOCK_GAP: i32 = 13;

/// Rich Edit uses UTF-16 offsets with one CR per paragraph. The reader strips
/// stray CR and NUL characters and turns each LF into one CR before insertion.
pub fn rich_units(s: &str) -> usize {
    s.encode_utf16().filter(|&u| u != 0 && u != 13).count()
}

/// UI-only byte ranges in the rendered transcript. The clipboard and provider
/// context use the unmarked text. Each follow-up preserves the preceding prefix.
#[derive(Default)]
pub struct Emphasis {
    pub answer_byte: usize,
    spans: Vec<Range<usize>>,
}

impl Emphasis {
    pub fn begin(&mut self, history: &str) {
        self.answer_byte = history.len();
        // A retry replaces just the latest answer.
        self.spans
            .truncate(self.spans.partition_point(|r| r.end <= self.answer_byte));
    }

    pub fn extend(&mut self, display: &mut AnswerText) {
        let base = self.answer_byte;
        self.spans
            .extend(display.bold.drain(..).map(|r| base + r.start..base + r.end));
    }

    /// Return just the overlapping spans, relative to this piece of text.
    pub fn within(&self, start: usize, len: usize) -> impl Iterator<Item = Range<usize>> + '_ {
        let first = self.spans.partition_point(|r| r.end <= start);
        self.spans[first..]
            .iter()
            .take_while(move |r| r.start < start + len)
            .map(move |r| r.start.saturating_sub(start)..(r.end - start).min(len))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Marker<'a> {
    pub prefix: &'a str,
    pub label: Option<&'a str>,
    pub indent: i32,
}

/// Require whitespace after the marker so decimal values, negative numbers
/// and version strings stay in the sentence.
fn marker(line: &str) -> Option<Marker<'_>> {
    let (prefix, indent) = if line.starts_with(['•', '-', '*']) {
        (line.chars().next()?.len_utf8(), 13)
    } else {
        let n = line.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=3).contains(&n) || !line[n..].starts_with(['.', ')']) {
            return None;
        }
        (n + 1, 10 * n as i32 + 10)
    };
    let (prefix, rest) = line.split_at(prefix);
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let label = rest
        .find(':')
        .filter(|&i| {
            (1..=56).contains(&rest[..i].trim().chars().count()) && rest[i + 1..].starts_with(' ')
        })
        .map(|i| &rest[..=i]);
    Some(Marker {
        prefix,
        label,
        indent,
    })
}

/// Shared by the selectable text and the native display-math view.
pub struct Paragraph<'a> {
    pub item: Option<Marker<'a>>,
    pub indent: i32,
    pub gap: i32,
}

impl<'a> Paragraph<'a> {
    pub fn new(line: &'a str, previous: &str) -> Self {
        let item = marker(line);
        // Keep a calculation under the instruction that introduced it.
        let indent = if item.is_none() && previous.trim_end().ends_with(':') {
            marker(previous).map_or(0, |m| m.indent)
        } else {
            0
        };
        let gap = if previous.trim().is_empty() {
            0
        } else if item.is_some() {
            BLOCK_GAP
        } else if indent != 0 {
            1
        } else {
            7
        };
        Self { item, indent, gap }
    }
}

#[derive(Debug)]
pub struct Formula {
    pub range: Range<usize>,
    pub source: String,
}

impl Formula {
    /// Leave inline fractions and radicals in the surrounding sentence.
    /// Include a trailing period in the display so it never gets a line of its own.
    pub fn standalone(&mut self, text: &str) -> bool {
        let Some(before) = text.get(..self.range.start) else {
            return false;
        };
        let Some(after) = text.get(self.range.end..) else {
            return false;
        };
        let prefix = before.rsplit('\n').next().unwrap_or("").trim();
        if !prefix.is_empty() && !prefix.ends_with(':') {
            return false;
        }
        let suffix = after.split('\n').next().unwrap_or("").trim();
        if matches!(suffix, "." | "," | ";") {
            self.source.push_str(suffix);
            self.range.end += after.find(suffix).unwrap() + suffix.len();
            true
        } else {
            suffix.is_empty()
        }
    }
}

#[derive(Default)]
pub struct AnswerText {
    pending: String,
    written: usize,
    previous: Option<char>,
    pub formulas: Vec<Formula>,
    bold: Vec<Range<usize>>,
}

impl AnswerText {
    pub fn pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn push(&mut self, token: &str, finished: bool) -> String {
        self.pending.push_str(token);
        let mut output = String::new();
        // A malformed delimiter must not hold an unbounded response.
        let end = finished || self.pending.len() >= 8192;
        let used = prose(
            &self.pending,
            end,
            &mut output,
            self.written,
            self.previous,
            &mut self.formulas,
            &mut self.bold,
        );
        self.written += output.len();
        self.previous = self.pending[..used].chars().next_back().or(self.previous);
        self.pending.drain(..used);
        output
    }
}

fn prose(
    input: &str,
    end: bool,
    out: &mut String,
    base: usize,
    previous: Option<char>,
    formulas: &mut Vec<Formula>,
    bold: &mut Vec<Range<usize>>,
) -> usize {
    let mut s = input;
    while !s.is_empty() {
        let plain = s
            .find(['$', '\\', '`', '*', '^', '_', ':'])
            .unwrap_or(s.len());
        out.push_str(&s[..plain]);
        s = &s[plain..];
        let Some(first) = s.chars().next() else { break };
        if !end && matches!(s, "$" | "\\" | "`" | "``" | "*" | "^" | "_") {
            break;
        }
        // Code is literal, including dollar signs, underscores and backslashes.
        if first == '`' {
            let fence = if s.starts_with("```") { "```" } else { "`" };
            let body = &s[fence.len()..];
            if let Some((code, rest)) = body.split_once(fence) {
                let code = if fence == "```" {
                    code.split_once('\n')
                        .map_or(code, |(_, lines)| lines)
                        .trim_end_matches('\n')
                } else {
                    code
                };
                out.push_str(code);
                s = rest;
                continue;
            }
            if !end {
                break;
            }
            out.push_str(s);
            return input.len();
        }
        if let Some(body) = s.strip_prefix("**") {
            // A bare exponent such as x**2 + y**2 can span several tokens.
            let left = input[..input.len() - s.len()]
                .chars()
                .next_back()
                .or(previous);
            if left.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, ')' | ']'))
                && body.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '(' | '+' | '-'))
            {
                out.push_str("**");
                s = body;
                continue;
            }
            if let Some((phrase, rest)) = body.split_once("**") {
                if !phrase.is_empty() && phrase.trim() == phrase {
                    let from = base + out.len();
                    prose(phrase, true, out, base, None, formulas, bold);
                    let to = base + out.len();
                    if to > from {
                        bold.push(from..to);
                    }
                    s = rest;
                    continue;
                }
            } else if !end && !body.starts_with(char::is_whitespace) {
                break;
            }
        }
        // A short inline label can share the line with prose. Keep longer
        // calculations after a colon together on a fresh line.
        let candidate = if let Some(after) = s.strip_prefix(':') {
            let after = after.trim_start_matches([' ', '\t']);
            if !end && matches!(after, "" | "\\" | "$") {
                break;
            }
            after
        } else {
            s
        };
        let delimiters = [("$$", "$$"), ("$", "$"), (r"\(", r"\)"), (r"\[", r"\]")];
        if let Some((open, close)) = delimiters
            .into_iter()
            .find(|(left, _)| candidate.starts_with(left))
        {
            let body = &candidate[open.len()..];
            let pair = body
                .match_indices(close)
                .find(|(i, _)| !body[..*i].ends_with('\\'));
            if let Some((pos, _)) = pair {
                let formula = &body[..pos];
                // Don't swallow the dollar signs in prices like "$5 to $10".
                let price = open == "$"
                    && formula.starts_with(|c: char| c.is_ascii_digit())
                    && formula.ends_with(char::is_whitespace);
                if !price && !formula.trim().is_empty() {
                    let rendered = math(formula, 0);
                    if first == ':'
                        && rendered.chars().count() >= 16
                        && rendered.contains(['=', '≈'])
                    {
                        out.push_str(":\n");
                    } else {
                        out.push_str(&s[..s.len() - candidate.len()]);
                    }
                    record(formulas, base + out.len(), formula, &rendered);
                    out.push_str(&rendered);
                    s = &body[pos + close.len()..];
                    continue;
                }
            } else if !end {
                break;
            } else if first != ':' && (open != "$" || body.contains(['=', '^', '_', '\\'])) {
                // A stopped or truncated stream can still contain useful math.
                out.push_str(&math(body, 0));
                return input.len();
            }
        }
        // Some models omit the math delimiters, e.g. "9.8 m/s^2".
        if let Some(power) = s.strip_prefix('^') {
            let digits = power.strip_prefix(['-', '+', '−']).unwrap_or(power);
            let count = digits.bytes().take_while(u8::is_ascii_digit).count();
            if !end && count == digits.len() {
                break;
            }
            if count != 0 {
                let rest = &digits[count..];
                out.push_str(&script(
                    &power[..power.len() - rest.len()].replace('-', "−"),
                    true,
                ));
                s = rest;
                continue;
            }
        }
        if s.starts_with(r"\\") {
            out.push_str(r"\\");
            s = &s[2..];
            continue;
        }
        // Models sometimes omit the delimiters around a definite integral.
        // Keep both limits and the integrand in one expression in that case.
        if first == '\\'
            && [r"\int", r"\iint", r"\iiint", r"\oint"].iter().any(|cmd| {
                s.strip_prefix(cmd)
                    .is_some_and(|tail| tail.starts_with(['_', '^']))
            })
        {
            let line = &s[..s.find(['\r', '\n']).unwrap_or(s.len())];
            if !end && line.len() == s.len() {
                break;
            }
            if !line.contains(['`', '$']) && !line.contains(r"\[") && !line.contains(r"\(") {
                let rendered = math(line, 0);
                record(formulas, base + out.len(), line, &rendered);
                out.push_str(&rendered);
                s = &s[line.len()..];
                continue;
            }
        }
        if first == '\\' || s.starts_with("_{") || s.starts_with("^{") {
            let mut rest = s;
            let part = atom(&mut rest, 0);
            if !end && (part.is_none() || rest.is_empty()) {
                break;
            }
            if let Some(part) = part {
                if part == " " {
                    out.push(' ');
                } else {
                    record(
                        formulas,
                        base + out.len(),
                        &s[..s.len() - rest.len()],
                        part.trim_matches(' '),
                    );
                    out.push_str(part.trim_matches(' '));
                }
                s = rest;
                continue;
            }
        }
        out.push(first);
        s = &s[first.len_utf8()..];
    }
    input.len() - s.len()
}

fn record(formulas: &mut Vec<Formula>, start: usize, source: &str, plain: &str) {
    if !plain.is_empty()
        && source.len() <= 2048
        && formulas.len() < 32
        && [
            r"\frac", r"\dfrac", r"\tfrac", r"\sqrt", r"\int", r"\iint", r"\iiint", r"\oint",
            r"\begin{",
        ]
        .iter()
        .any(|s| source.contains(s))
    {
        formulas.push(Formula {
            range: start..start + plain.len(),
            source: source.into(),
        });
    }
}

fn matrix_rows<'a>(s: &mut &'a str, env: &str) -> Option<Vec<Vec<&'a str>>> {
    let end = format!("\\end{{{env}}}");
    let (body, tail) = s.split_once(&end)?;
    let rows: Vec<Vec<_>> = body
        .trim()
        .trim_end_matches(r"\\")
        .split(r"\\")
        .map(|row| row.split('&').map(str::trim).collect())
        .collect();
    *s = tail;
    Some(rows)
}

fn matrix(env: &str) -> bool {
    matches!(
        env,
        "matrix" | "bmatrix" | "pmatrix" | "vmatrix" | "Vmatrix" | "Bmatrix" | "smallmatrix"
    )
}

fn math(mut s: &str, depth: usize) -> String {
    if depth >= 24 {
        return s.to_owned();
    }
    let mut out = String::new();
    while !s.is_empty() {
        let before = s;
        let ch = s.chars().next().unwrap();
        match ch {
            '\\' | '^' | '_' | '{' => {
                if let Some(part) = atom(&mut s, depth) {
                    out.push_str(&part);
                    continue;
                }
                // Don't repeatedly parse nested malformed arguments.
                out.push_str(before);
                break;
            }
            '=' | '<' | '>' | '≈' | '×' | '·' | '±' | '≤' | '≥' => {
                out.push(' ');
                out.push(ch);
                out.push(' ');
            }
            '-' | '−' | '+' => {
                let sign = if ch == '+' { '+' } else { '−' };
                let left = out.trim_end();
                if left.is_empty()
                    || left.ends_with([
                        '(', '[', '=', '≈', '±', '·', '×', '/', '<', '>', '≤', '≥', ',', '−', '+',
                    ])
                {
                    out.push(sign);
                } else {
                    out.push(' ');
                    out.push(sign);
                    out.push(' ');
                }
            }
            '&' => {}
            '~' => out.push(' '),
            _ => out.push(ch),
        }
        s = &before[ch.len_utf8()..];
    }
    out.trim()
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

// Take a balanced argument. A missing brace may just be in the next SSE token.
fn group<'a>(s: &mut &'a str) -> Option<&'a str> {
    let body = s.strip_prefix('{')?;
    let mut level = 1;
    let mut escaped = false;
    for (i, ch) in body.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '{' => level += 1,
            '}' => {
                level -= 1;
                if level == 0 {
                    *s = &body[i + 1..];
                    return Some(&body[..i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn argument(s: &mut &str, depth: usize) -> Option<String> {
    *s = s.trim_start();
    atom(s, depth + 1)
}

fn atom(s: &mut &str, depth: usize) -> Option<String> {
    if depth >= 24 {
        return None;
    }
    let ch = s.chars().next()?;
    if ch == '{' {
        return Some(math(group(s)?, depth + 1));
    }
    *s = &s[ch.len_utf8()..];
    if matches!(ch, '_' | '^') {
        // Models also use calculator syntax inside math delimiters, e.g. 10^-3.
        if ch == '^' {
            if let Some(digits) = s.strip_prefix(['-', '−', '+']) {
                let count = digits.bytes().take_while(u8::is_ascii_digit).count();
                if count > 0 {
                    let sign = if s.starts_with('+') { '+' } else { '−' };
                    *s = &digits[count..];
                    return Some(script(&format!("{sign}{}", &digits[..count]), true));
                }
            }
        }
        let arg = argument(s, depth)?;
        return Some(script(&arg, ch == '^'));
    }
    if ch != '\\' {
        return Some(ch.into());
    }
    let n = s.bytes().take_while(u8::is_ascii_alphabetic).count();
    if n == 0 {
        let c = s.chars().next()?;
        *s = &s[c.len_utf8()..];
        return Some(match c {
            ',' | ';' | ':' | ' ' => " ".into(),
            '!' => String::new(),
            '\\' => "\n".into(),
            '$' | '%' | '#' | '&' | '_' | '{' | '}' => c.into(),
            _ => format!("\\{c}"),
        });
    }
    let name = &s[..n];
    *s = &s[n..];
    match name {
        "text" | "textrm" | "textnormal" | "textbf" | "textit" | "mbox" | "operatorname" => {
            *s = s.trim_start();
            Some(group(s)?.replace("\\%", "%").replace("\\ ", " "))
        }
        "mathrm" | "mathbf" | "mathit" | "mathsf" | "mathcal" | "boldsymbol" | "boxed" => {
            argument(s, depth)
        }
        "frac" | "dfrac" | "tfrac" => {
            let num = argument(s, depth)?;
            let den = argument(s, depth)?;
            let wrap = |v: String| {
                if v.chars().count() == 1 || v.parse::<f64>().is_ok() {
                    v
                } else {
                    format!("({v})")
                }
            };
            Some(match (num.as_str(), den.as_str()) {
                ("1", "2") => "½".into(),
                ("1", "3") => "⅓".into(),
                ("2", "3") => "⅔".into(),
                ("1", "4") => "¼".into(),
                ("3", "4") => "¾".into(),
                _ => {
                    let fraction = format!("{}/{}", wrap(num), wrap(den));
                    // A following power or juxtaposed factor applies to the
                    // whole fraction, not only its denominator.
                    if s.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '^' | '_' | '('))
                    {
                        format!("({fraction})")
                    } else {
                        fraction
                    }
                }
            })
        }
        "sqrt" => {
            let mut index = String::new();
            if let Some(body) = s.strip_prefix('[') {
                let (degree, rest) = body.split_once(']')?;
                *s = rest;
                index = script(degree, true);
            }
            let arg = argument(s, depth)?;
            Some(if arg.chars().count() == 1 || arg.parse::<u64>().is_ok() {
                format!("{index}√{arg}")
            } else {
                format!("{index}√({arg})")
            })
        }
        "vec" | "hat" | "bar" | "overline" | "dot" | "ddot" => {
            Some(format!("{name}({})", argument(s, depth)?))
        }
        "begin" | "end" => {
            let env = group(s)?;
            if name == "begin" && env == "array" {
                *s = s.trim_start();
                let _alignment = group(s)?;
                // Keep cell boundaries, including empty values, in selectable
                // text. Dropping '&' would merge adjacent numbers.
                let rows = matrix_rows(s, env)?;
                let mut lines = Vec::new();
                for row in rows {
                    if row.len() == 1 && row[0] == r"\hline" {
                        continue;
                    }
                    let values = row
                        .into_iter()
                        .map(|cell| math(cell.trim_start_matches(r"\hline").trim(), depth + 1))
                        .collect::<Vec<_>>();
                    lines.push(format!("| {} |", values.join(" | ")));
                }
                return Some(lines.join("\n"));
            }
            if name == "begin" && matrix(env) {
                let rows = matrix_rows(s, env)?;
                let rows = rows
                    .into_iter()
                    .map(|row| {
                        row.into_iter()
                            .map(|cell| math(cell, depth + 1))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                let (left, right) = match env {
                    "pmatrix" => ("(", ")"),
                    "vmatrix" => ("|", "|"),
                    "Vmatrix" => ("‖", "‖"),
                    "Bmatrix" => ("{", "}"),
                    _ => ("[", "]"),
                };
                return Some(format!("{left}{rows}{right}"));
            }
            Some(match env {
                "aligned" | "align" | "align*" | "equation" | "equation*" | "gathered" => {
                    String::new()
                }
                _ => format!("\\{name}{{{env}}}"),
            })
        }
        "Delta" | "nabla" | "partial" if depth == 0 => {
            *s = s.trim_start_matches(' ');
            Some(symbol(name)?.into())
        }
        _ => Some(match symbol(name) {
            Some(value) => value.into(),
            None => format!("\\{name}"),
        }),
    }
}

fn script(value: &str, upper: bool) -> String {
    if upper && value == "°" {
        return "°".into();
    }
    let (normal, raised) = if upper {
        (
            "0123456789+−=()abcdefghijklmnoprstuvwxyz",
            "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻ",
        )
    } else {
        (
            "0123456789+−=()aehijklmnoprstuvx",
            "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ",
        )
    };
    let converted: Option<String> = value
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| {
            normal
                .chars()
                .zip(raised.chars())
                .find_map(|(a, b)| (a == c).then_some(b))
        })
        .collect();
    converted.unwrap_or_else(|| {
        if upper {
            format!("^({value})")
        } else {
            format!("[{value}]")
        }
    })
}

#[rustfmt::skip]
fn symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "left" | "right" | "big" | "Big" | "displaystyle" | "textstyle" | "limits" | "nonumber" => "",
        "quad" | "qquad" | "thinspace" | "enspace" => " ",
        "cdot" | "cdotp" => " · ", "times" => " × ", "div" => " ÷ ",
        "pm" => " ± ", "mp" => " ∓ ", "approx" => " ≈ ", "simeq" => " ≃ ",
        "equiv" => " ≡ ", "neq" | "ne" => " ≠ ", "leq" | "le" => " ≤ ", "geq" | "ge" => " ≥ ",
        "to" | "rightarrow" => " → ", "Rightarrow" | "implies" => " ⇒ ", "leftarrow" => " ← ",
        "leftrightarrow" => " ↔ ", "Leftrightarrow" | "iff" => " ⇔ ", "propto" => " ∝ ",
        "in" => " ∈ ", "notin" => " ∉ ", "cup" => " ∪ ", "cap" => " ∩ ", "subseteq" => " ⊆ ",
        "infty" => "∞", "sum" => "∑", "prod" => "∏", "int" => "∫", "iint" => "∬",
        "iiint" => "∭", "oint" => "∮", "partial" => "∂", "nabla" => "∇",
        "circ" | "degree" => "°", "angle" => "∠", "perp" => "⊥", "parallel" => "∥",
        "ldots" | "cdots" | "dots" => "…", "vert" | "lvert" | "rvert" => "|",
        "alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ", "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ", "eta" => "η", "theta" | "vartheta" => "θ", "iota" => "ι", "kappa" => "κ",
        "lambda" => "λ", "mu" => "μ", "nu" => "ν", "xi" => "ξ", "pi" => "π", "rho" => "ρ",
        "sigma" => "σ", "tau" => "τ", "upsilon" => "υ", "phi" | "varphi" => "φ", "chi" => "χ",
        "psi" => "ψ", "omega" => "ω", "Gamma" => "Γ", "Delta" => "Δ", "Theta" => "Θ",
        "Lambda" => "Λ", "Xi" => "Ξ", "Pi" => "Π", "Sigma" => "Σ", "Phi" => "Φ",
        "Psi" => "Ψ", "Omega" => "Ω", "ell" => "ℓ", "hbar" => "ℏ",
        "sin" => "sin", "cos" => "cos", "tan" => "tan", "cot" => "cot", "log" => "log",
        "ln" => "ln", "lim" => "lim", "exp" => "exp", "max" => "max", "min" => "min",
        _ => return None,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const PHYSICS: &str = r"**C. −200 J**

At terminal velocity, **net force is zero**, so air resistance force equals weight: $F_{\text{air}} = mg$. Work done by air resistance is negative as it opposes displacement: $W = -F_{\text{air}} \cdot d = -mgd$.

$W = -(4.0\,\text{kg})(9.8\,\text{m/s}^2)(5.0\,\text{m}) \approx -196\,\text{J} \approx -200\,\text{J}$";
    pub const DISPLAY: &str = "C. −200 J

At terminal velocity, net force is zero, so air resistance force equals weight: Fₐᵢᵣ = mg. Work done by air resistance is negative as it opposes displacement:
W = −Fₐᵢᵣ · d = −mgd.

W = −(4.0 kg)(9.8 m/s²)(5.0 m) ≈ −196 J ≈ −200 J";

    fn check(source: &str, expected: &str) {
        assert_eq!(AnswerText::default().push(source, true), expected);
        let mut formatter = AnswerText::default();
        let mut streamed = String::new();
        for c in source.chars() {
            streamed.push_str(&formatter.push(&c.to_string(), false));
            assert!(expected.starts_with(&streamed), "{streamed:?}");
        }
        streamed.push_str(&formatter.push("", true));
        assert_eq!(streamed, expected);
        assert!(!formatter.pending());
    }

    #[test]
    fn bold_offsets_follow_rendered_unicode_at_every_stream_boundary() {
        let source = "🧪 Çözüm: **hidrojen bağları** önemlidir.\r\n\
                      2. İvme **9.8 m/s^2** olur; **$x_0$** değişmez.";
        let expected = "🧪 Çözüm: hidrojen bağları önemlidir.\r\n\
                        2. İvme 9.8 m/s² olur; x₀ değişmez.";
        check(source, expected);
        for split in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
            let mut stream = AnswerText::default();
            let mut emphasis = Emphasis::default();
            let mut plain = stream.push(&source[..split], false);
            emphasis.extend(&mut stream);
            plain.push_str(&stream.push(&source[split..], true));
            emphasis.extend(&mut stream);
            assert_eq!(plain, expected);
            let bold: Vec<_> = emphasis.within(0, plain.len()).map(|r| &plain[r]).collect();
            assert_eq!(
                bold,
                ["hidrojen bağları", "9.8 m/s²", "x₀"],
                "split {split}"
            );
        }
        assert_eq!(rich_units("🧪 Ç\r\n\0"), 5);
    }

    #[test]
    fn retry_keeps_previous_emphasis_and_discards_only_the_replaced_answer() {
        let mut emphasis = Emphasis::default();
        let mut stream = AnswerText::default();
        let first = stream.push("Bir **bağ**.", true);
        emphasis.extend(&mut stream);
        let history = format!("{first}\n\nYou: Neden?\n\n");
        emphasis.begin(&history);
        let mut reply = AnswerText::default();
        let second = reply.push("İki **önemli\nsatır** var.", true);
        emphasis.extend(&mut reply);
        let line2 = second.find("satır").unwrap();
        let bold: Vec<_> = emphasis
            .within(history.len() + line2, second.len() - line2)
            .map(|r| &second[line2..][r])
            .collect();
        assert_eq!(bold, ["satır"]);
        emphasis.begin(&history);
        assert_eq!(emphasis.spans.len(), 1);
        assert_eq!(&history[emphasis.spans[0].clone()], "bağ");
        emphasis.begin("");
        assert!(emphasis.spans.is_empty());
    }

    #[test]
    fn emphasis_does_not_parse_code_or_change_literal_asterisks() {
        let mut stream = AnswerText::default();
        let source = "Use `**literal**` and `x**2`.\n```python\nprint('**value**')\n```\n\
                      **Result**: 2 * 3 = 6.";
        let expected = "Use **literal** and x**2.\nprint('**value**')\nResult: 2 * 3 = 6.";
        check(source, expected);
        assert_eq!(stream.push(source, true), expected);
        assert_eq!(stream.bold.len(), 1);
        assert_eq!(&expected[stream.bold[0].clone()], "Result");
        check("x**2 + y**2 = **25**", "x**2 + y**2 = 25");
        check("(a + b)**(-1) and 2 ** 3", "(a + b)**(-1) and 2 ** 3");
    }

    #[test]
    fn list_markers_keep_numbers_units_and_indented_code_literal() {
        for line in [
            "3.14 radians",
            "-5 °C",
            "2.0.1",
            "  1. indented",
            "2026. Report",
            "x = 1.",
        ] {
            assert!(marker(line).is_none(), "{line}");
        }
        let first = marker("1. Bağları karşılaştır: HCl ve HF").unwrap();
        assert_eq!(first.prefix, "1.");
        assert_eq!(first.label, Some(" Bağları karşılaştır:"));
        assert!(marker("10) Divide:").unwrap().indent > first.indent);
        assert_eq!(marker("• 08:30").unwrap().label, None);
        assert_eq!(marker("- 2 × 3").unwrap().prefix, "-");
        let calc = Paragraph::new("5x = 25", "1. Subtract 7:");
        let step = Paragraph::new("2. Divide by 5", "5x = 25");
        assert_eq!(calc.indent, first.indent);
        assert!(step.gap > calc.gap);
        assert_eq!(Paragraph::new("2. Divide", "").gap, 0);
    }

    #[test]
    fn physics_answer_has_clean_units_and_scripts_at_every_token_boundary() {
        check(PHYSICS, DISPLAY);
        check(r"Hız: \(v_0=9.8\,\mathrm{m/s^2}\)", "Hız: v₀ = 9.8 m/s²");
        check(
            r"F_{\text{air}} \cdot d \approx 10^-12 J",
            "Fₐᵢᵣ · d ≈ 10⁻¹² J",
        );
    }

    #[test]
    fn math_preserves_grouping_and_common_symbols() {
        check(
            r"\[\boxed{x=\frac{-b\pm\sqrt{b^2-4ac}}{2a}}\]",
            "x = (−b ± √(b² − 4ac))/(2a)",
        );
        check(r"$$E_k=\tfrac{1}{2}mv^2$$", "Eₖ = ½mv²");
        check(
            r"$\theta = 60^\circ,\quad \Delta t \leq 2\times10^{-3}\,\text{s}$",
            "θ = 60°, Δt ≤ 2 × 10⁻³ s",
        );
        check(r"$x_{12}^{n+1} + F_{\text{drag}}$", "x₁₂ⁿ⁺¹ + F[drag]");
        check(
            r"$$\begin{aligned}a&=1\\b&=2\end{aligned}$$",
            "a = 1\nb = 2",
        );
    }

    #[test]
    fn math_keeps_signed_powers_and_table_values_separate_when_streamed() {
        check(r"$10^-12 \times \frac{2}{5}x$", "10⁻¹² × (2/5)x");
        check(r"$\frac{a}{b}^2$", "(a/b)²");
        check(
            r"\[\begin{array}{c|rr}\hline A&12&3\\B&&-4\\\hline\end{array}\]",
            "| A | 12 | 3 |\n| B | | −4 |",
        );
    }

    #[test]
    fn display_formulas_keep_their_unicode_offsets_across_stream_boundaries() {
        let mut stream = AnswerText::default();
        let source = r"Δ: \[\int_0^1 \frac{1}{\sqrt{x}}\,dx=2\] and $\begin{pmatrix}1&2\\3&4\end{pmatrix}$ then `\sqrt{z}`.";
        let mut rendered = String::new();
        for ch in source.chars() {
            rendered.push_str(&stream.push(&ch.to_string(), false));
        }
        rendered.push_str(&stream.push("", true));
        assert_eq!(stream.formulas.len(), 2);
        assert!(rendered[stream.formulas[0].range.clone()].contains("∫₀¹"));
        assert_eq!(&rendered[stream.formulas[1].range.clone()], "(1, 2; 3, 4)");
        assert!(rendered.ends_with(r"then \sqrt{z}."));
        check(
            r"\begin{bmatrix}a & \sqrt{b}\\-1 & \frac{3}{4}\end{bmatrix}",
            "[a, √b; −1, ¾]",
        );
        check(r"$\sqrt[3]{x+1}$", "³√(x + 1)");
        check(r"\int_0^1 x^2\,dx=\frac{1}{3}", "∫₀¹ x² dx = ⅓");
    }

    #[test]
    fn keep_inline_expressions_in_the_sentence_and_display_equations_separately() {
        let mut stream = AnswerText::default();
        let answer = stream.push(
            "Use $\\frac{1}{2}$ of the total.\n\\[\\iint_D x\\,dy\\,dx\\].\n\\[\\sqrt[3]{27}=3\\]",
            true,
        );
        stream.formulas.retain_mut(|f| f.standalone(&answer));
        assert_eq!(stream.formulas.len(), 2);
        assert_eq!(&answer[stream.formulas[0].range.clone()], "∬[D] x dy dx.");
        assert_eq!(&answer[stream.formulas[1].range.clone()], "³√27 = 3");
    }

    #[test]
    fn preserve_prices_literal_code_and_non_math_text() {
        check("Maliyet: $5 to $10.", "Maliyet: $5 to $10.");
        check(
            r"Bir `price_usd = '$5'` örneği.",
            "Bir price_usd = '$5' örneği.",
        );
        check("```rust\nlet a_b = x ^ 2;\n```", "let a_b = x ^ 2;");
        for text in [
            r"C:\Examples\notes.txt",
            r"\\server\folder",
            "A_B: Çözüm 你好 • 2 × 5 = 10",
            "2 * 3",
            "€4.50",
        ] {
            check(text, text);
        }
    }

    #[test]
    fn stream_flushes_partial_answers_without_rewriting_visible_text() {
        let mut text = AnswerText::default();
        assert_eq!(text.push("Hız: $v_", false), "Hız");
        assert_eq!(text.push("0 = 5\\,", false), "");
        assert_eq!(text.push("\\text{m/s}", true), ": v₀ = 5 m/s");
        assert!(!text.pending());
        let deep = format!("${}x{}$", "{".repeat(2000), "}".repeat(2000));
        assert!(text.push(&deep, true).contains('x'));
    }
}
