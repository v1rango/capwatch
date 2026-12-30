//! English rendering of the Persian probe messages.
//!
//! Rust stays the single source of truth for what a provider reports; the web UI can be switched
//! to English, so every snapshot carries an English twin of its human text (see `model.rs`).
//! Known strings go through the exact table below; strings assembled with numbers at runtime are
//! handled by `pattern`. Unknown text falls back to the original rather than disappearing.

/// Convert Persian digits (and the Arabic-Indic ones) to ASCII digits.
pub fn latin_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '۰'..='۹' => char::from_u32('0' as u32 + (c as u32 - '۰' as u32)).unwrap_or(c),
            '٠'..='٩' => char::from_u32('0' as u32 + (c as u32 - '٠' as u32)).unwrap_or(c),
            other => other,
        })
        .collect()
}

/// Translate a Persian provider string to English. Returns the input unchanged when it has no
/// Persian characters (agent names, model groups) or when no translation is known.
pub fn en(fa: &str) -> String {
    let trimmed = fa.trim();
    if let Some(hit) = lookup(trimmed) {
        return hit.to_string();
    }
    if let Some(hit) = pattern(trimmed) {
        return hit;
    }
    trimmed.to_string()
}

fn lookup(s: &str) -> Option<&'static str> {
    Some(match s {
        // ---- shared window labels -------------------------------------------------------
        "۵ ساعته" => "5-hour",
        "هفتگی" => "Weekly",
        "ماهانه" => "Monthly",

        // ---- Antigravity -----------------------------------------------------------------
        "سهمیه از Antigravity CLI" => "Quota via Antigravity CLI",
        "CLI «agy» پیدا نشد؛ Antigravity CLI را نصب کنید." => {
            "The “agy” CLI was not found; install Antigravity CLI."
        }
        "agy در زمان مقرر پاسخ نداد." => "agy did not answer in time.",
        // Exact literal from `antigravity.rs` (note the half-space inside «یک‌بار»).
        "برای Antigravity وارد حساب Google نشده\u{200c}اید؛ یک\u{200c}بار «agy» را اجرا و وارد شوید." => {
            "You are not signed in to Antigravity with a Google account; run “agy” once and sign in."
        }
        "نامشخص" => "unknown",
        "agy هیچ پنجرهٔ سهمیه‌ای برنگرداند." => "agy returned no quota windows.",

        // ---- Claude Code -------------------------------------------------------------------
        "سهمیهٔ Claude Code" => "Claude Code quota",
        "وارد Claude Code نشده‌اید؛ در ترمینال «claude» را اجرا کنید و وارد شوید." => {
            "You are not signed in to Claude Code; run “claude” in a terminal and sign in."
        }
        "نشست Claude Code منقضی شده؛ «claude» را یک‌بار اجرا کنید تا تازه شود." => {
            "Your Claude Code session has expired; run “claude” once to refresh it."
        }
        "پاسخ Anthropic پنجرهٔ سهمیه‌ای نداشت (شاید طرح Enterprise باشد)." => {
            "Anthropic's response had no quota windows (maybe an Enterprise plan)."
        }
        "توکن Claude Code پذیرفته نشد؛ «claude» را اجرا کنید و دوباره وارد شوید." => {
            "The Claude Code token was rejected; run “claude” and sign in again."
        }
        "Anthropic: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود." => {
            "Anthropic: rate limited; will retry shortly."
        }
        "Anthropic: پاسخ سرور قابل خواندن نبود." => "Anthropic: the server response could not be read.",
        "Anthropic: اتصال به سرور برقرار نشد." => "Anthropic: could not connect to the server.",
        "هفتگی Opus" => "Weekly Opus",
        "هفتگی (محدود به مدل)" => "Weekly (model-scoped)",

        // ---- Codex ---------------------------------------------------------------------------
        "سهمیهٔ Codex" => "Codex quota",
        "نشست زندهٔ Codex پذیرفته نشد؛ نمایش از آخرین نشست محلی." => {
            "The live Codex session was rejected; showing the last local session."
        }
        "Codex فعلاً محدودیت نرخ دارد؛ نمایش از آخرین نشست محلی." => {
            "Codex is rate limited right now; showing the last local session."
        }
        "اتصال زنده به Codex ممکن نشد؛ نمایش از آخرین نشست محلی." => {
            "Could not reach Codex live; showing the last local session."
        }
        "برای Codex وارد نشده‌اید؛ نمایش از آخرین نشست محلی." => {
            "You are not signed in to Codex; showing the last local session."
        }
        "پاسخ زندهٔ Codex پنجره‌ای نداشت؛ نمایش از آخرین نشست محلی." => {
            "The live Codex reply had no windows; showing the last local session."
        }
        "نشست Codex منقضی یا نامعتبر است؛ «codex» را دوباره اجرا کنید." => {
            "The Codex session is expired or invalid; run “codex” again."
        }
        "Codex: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود." => {
            "Codex: rate limited; will retry shortly."
        }
        "Codex: پاسخ سرور قابل خواندن نبود." => "Codex: the server response could not be read.",
        "Codex: اتصال به سرور برقرار نشد." => "Codex: could not connect to the server.",
        "برای Codex وارد نشده‌اید؛ «codex» را اجرا و وارد شوید." => {
            "You are not signed in to Codex; run “codex” and sign in."
        }
        "پاسخ Codex پنجرهٔ سهمیه‌ای نداشت." => "Codex's response had no quota windows.",
        "نشست فعلی" => "Current session",
        "بازهٔ بلندتر" => "Longer window",

        // ---- Grok ------------------------------------------------------------------------------
        "سهمیهٔ Grok Build" => "Grok Build quota",
        "نشست Grok CLI پیدا نشد؛ «grok» را اجرا و وارد شوید." => {
            "No Grok CLI session found; run “grok” and sign in."
        }
        "در auth.json نشست xAI معتبری نبود؛ «grok» را دوباره وارد کنید." => {
            "No valid xAI session in auth.json; sign in with “grok” again."
        }
        "نشست Grok منقضی شده (توکن حدوداً ۶ساعته است)؛ «grok» را یک‌بار اجرا کنید تا تازه شود." => {
            "The Grok session has expired (tokens last about 6 hours); run “grok” once to refresh it."
        }
        "حساب Grok سهمیهٔ متریک‌دار ندارد." => "This Grok account has no metered quota.",
        "نشست Grok پذیرفته نشد؛ «grok» را یک‌بار اجرا کنید تا توکن تازه شود." => {
            "The Grok session was rejected; run “grok” once to refresh the token."
        }
        "Grok: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود." => {
            "Grok: rate limited; will retry shortly."
        }
        "Grok: پاسخ سرور قابل خواندن نبود." => "Grok: the server response could not be read.",
        "Grok: اتصال به سرور برقرار نشد." => "Grok: could not connect to the server.",

        // ---- OpenCode --------------------------------------------------------------------------
        "سهمیهٔ OpenCode Go" => "OpenCode Go quota",
        "برای دیدن سهمیهٔ OpenCode Go وارد شوید: «opencode auth login»." => {
            "Sign in to see your OpenCode Go quota: run “opencode auth login”."
        }
        "اشتراک OpenCode Go روی این حساب پنجرهٔ سهمیه‌ای ندارد." => {
            "The OpenCode Go subscription on this account has no quota windows."
        }
        "کلید یا نشست OpenCode پذیرفته نشد؛ در کنسول OpenCode کلید تازه بسازید یا دوباره وارد شوید." => {
            "The OpenCode key or session was rejected; create a new key in the OpenCode console or sign in again."
        }
        "OpenCode: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود." => {
            "OpenCode: rate limited; will retry shortly."
        }
        "این حساب اشتراک OpenCode Go فعال ندارد." => "This account has no active OpenCode Go subscription.",
        "OpenCode: پاسخ سرور قابل خواندن نبود." => "OpenCode: the server response could not be read.",
        "OpenCode: اتصال به سرور برقرار نشد." => "OpenCode: could not connect to the server.",

        // ---- ZCode / Z.ai ------------------------------------------------------------------------
        "طرح GLM Coding Plan (Z.ai)" => "GLM Coding Plan (Z.ai)",
        "کلید Z.ai پیدا نشد؛ GLM_API_KEY را تنظیم کنید یا در ZCode وارد شوید (گواهی رمز‌شدهٔ ZCode خوانده نمی‌شود)." => {
            "No Z.ai key found; set GLM_API_KEY or sign in with ZCode (ZCode's encrypted credentials are not read)."
        }
        "کلید Z.ai پذیرفته نشد (منقضی شده؟)؛ کلید تازه از کنسول Z.ai بگیرید." => {
            "The Z.ai key was rejected (expired?); get a new key from the Z.ai console."
        }
        "کنسول Z.ai پنجره‌ای برنگرداند (شاید طرح Coding Plan فعال نیست)." => {
            "The Z.ai console returned no windows (maybe no active Coding Plan)."
        }
        "کلید Z.ai پذیرفته نشد؛ کلید تازه از کنسول Z.ai بگیرید." => {
            "The Z.ai key was rejected; get a new key from the Z.ai console."
        }
        "Z.ai: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود." => "Z.ai: rate limited; will retry shortly.",
        "Z.ai: پاسخ سرور قابل خواندن نبود." => "Z.ai: the server response could not be read.",
        "Z.ai: اتصال به سرور برقرار نشد." => "Z.ai: could not connect to the server.",
        "ماهانهٔ MCP" => "Monthly MCP",
        "پنجرهٔ دیگر" => "Other window",

        _ => return None,
    })
}

/// Runtime-built strings: numbers, codes, plan names and durations.
fn pattern(s: &str) -> Option<String> {
    // "<Prefix>: سرور با کد <code> پاسخ داد."
    for prefix in ["Anthropic", "Codex", "Grok", "OpenCode", "Z.ai"] {
        let head = format!("{prefix}: سرور با کد ");
        if let Some(rest) = s.strip_prefix(&head) {
            if let Some(code) = rest.strip_suffix(" پاسخ داد.") {
                return Some(format!("{prefix}: the server answered with code {}.", latin_digits(code)));
            }
        }
    }

    if let Some(rest) = s.strip_prefix("کنسول Z.ai درخواست را رد کرد (کد ") {
        if let Some(code) = rest.strip_suffix(").") {
            return Some(format!(
                "The Z.ai console rejected the request (code {}).",
                latin_digits(code)
            ));
        }
    }

    if let Some(rest) = s.strip_prefix("agy با خطا خارج شد (کد ") {
        if let Some(code) = rest.strip_suffix(").") {
            let code = latin_digits(code);
            let code = if code == "نامشخص" { "unknown".to_string() } else { code };
            return Some(format!("agy exited with an error (code {code})."));
        }
    }

    if let Some(rest) = s.strip_prefix("اجرای agy ناموفق بود: ") {
        return Some(format!("Running agy failed: {rest}"));
    }

    if let Some(rest) = s.strip_prefix("Codex · طرح ") {
        return Some(format!("Codex · {rest} plan"));
    }

    if let Some(rest) = s.strip_prefix("باقی‌مانده: ") {
        return Some(format!("Remaining: {rest}"));
    }

    if let Some(rest) = s.strip_prefix("اعتبار ") {
        return Some(format!("{rest} balance"));
    }

    // "هفتگی <name>" (e.g. "هفتگی Grok"); exact labels are already handled by `lookup`.
    if let Some(rest) = s.strip_prefix("هفتگی ") {
        if !rest.is_empty() {
            return Some(format!("Weekly · {rest}"));
        }
    }

    // Duration labels: "۳۰ دقیقه" → "30 min", "۲ ساعته" → "2-hour", "۳ روزه" → "3-day", "۲ هفته" → "2-week".
    for (suffix, unit) in [(" دقیقه", "min"), (" ساعته", "hour"), (" روزه", "day"), (" هفته", "week")] {
        if let Some(num) = s.strip_suffix(suffix) {
            let d = latin_digits(num);
            if !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) {
                return Some(if unit == "min" {
                    format!("{d} min")
                } else {
                    format!("{d}-{unit}")
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_persian(s: &str) -> bool {
        s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
    }

    /// Collect every plain string literal `"..."` in Rust source outside line comments.
    fn string_literals(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut chars = src.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '/' && chars.peek() == Some(&'/') {
                // line comment: skip to end of line
                for n in chars.by_ref() {
                    if n == '\n' {
                        break;
                    }
                }
            } else if c == '"' {
                let mut lit = String::new();
                while let Some(n) = chars.next() {
                    match n {
                        '\\' => {
                            if let Some(esc) = chars.next() {
                                match esc {
                                    'n' => lit.push('\n'),
                                    't' => lit.push('\t'),
                                    'u' => {
                                        // `\u{200c}` style escape
                                        if chars.peek() == Some(&'{') {
                                            chars.next();
                                            let mut hex = String::new();
                                            for h in chars.by_ref() {
                                                if h == '}' {
                                                    break;
                                                }
                                                hex.push(h);
                                            }
                                            if let Some(ch) = u32::from_str_radix(&hex, 16)
                                                .ok()
                                                .and_then(char::from_u32)
                                            {
                                                lit.push(ch);
                                            }
                                        }
                                    }
                                    other => lit.push(other),
                                }
                            }
                        }
                        '"' => break,
                        other => lit.push(other),
                    }
                }
                out.push(lit);
            }
        }
        out
    }

    /// Guard against drift: every Persian message in the provider adapters must have an English
    /// twin, otherwise the EN interface would silently fall back to Persian.
    #[test]
    fn every_provider_message_has_an_english_twin() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/providers");
        let mut missing = Vec::new();
        let mut checked = 0usize;
        for entry in std::fs::read_dir(&dir).expect("read src/providers") {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let production = src.split("#[cfg(test)]").next().unwrap_or(&src);
            for lit in string_literals(production) {
                if !has_persian(&lit) {
                    continue;
                }
                // Runtime placeholders (`{}`, `{e}`, `{code}`) are filled with a dummy value.
                let sample = fill_placeholders(&lit);
                checked += 1;
                let translated = en(&sample);
                if has_persian(&translated) {
                    missing.push(format!("{}: {lit:?} → {translated:?}", path.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        assert!(checked > 50, "expected to find the provider messages, found {checked}");
        assert!(missing.is_empty(), "untranslated provider messages:\n{}", missing.join("\n"));
    }

    fn fill_placeholders(s: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        loop {
            match rest.find('{') {
                Some(open) => {
                    out.push_str(&rest[..open]);
                    match rest[open..].find('}') {
                        Some(close) => {
                            out.push('1');
                            rest = &rest[open + close + 1..];
                        }
                        None => {
                            out.push_str(&rest[open..]);
                            break;
                        }
                    }
                }
                None => {
                    out.push_str(rest);
                    break;
                }
            }
        }
        out
    }

    #[test]
    fn every_known_message_has_an_english_twin() {
        // Sample of every family of messages; each must translate to non-Persian text.
        for fa in [
            "سهمیه از Antigravity CLI",
            "۵ ساعته",
            "هفتگی",
            "ماهانه",
            "هفتگی Opus",
            "ماهانهٔ MCP",
            "پنجرهٔ دیگر",
            "نشست فعلی",
            "بازهٔ بلندتر",
            "سهمیهٔ OpenCode Go",
            "طرح GLM Coding Plan (Z.ai)",
            "CLI «agy» پیدا نشد؛ Antigravity CLI را نصب کنید.",
            "کنسول Z.ai پنجره‌ای برنگرداند (شاید طرح Coding Plan فعال نیست).",
        ] {
            let en = en(fa);
            assert_ne!(en, fa, "no translation for {fa}");
            assert!(!has_persian(&en), "still Persian: {en}");
        }
    }

    #[test]
    fn runtime_patterns_translate() {
        assert_eq!(en("Anthropic: سرور با کد ۵۲۹ پاسخ داد."), "Anthropic: the server answered with code 529.");
        assert_eq!(en("کنسول Z.ai درخواست را رد کرد (کد ۴۰۱)."), "The Z.ai console rejected the request (code 401).");
        assert_eq!(en("agy با خطا خارج شد (کد ۱)."), "agy exited with an error (code 1).");
        assert_eq!(en("agy با خطا خارج شد (کد نامشخص)."), "agy exited with an error (code unknown).");
        assert_eq!(en("اجرای agy ناموفق بود: No such file"), "Running agy failed: No such file");
        assert_eq!(en("Codex · طرح Plus"), "Codex · Plus plan");
        assert_eq!(en("۳۰ دقیقه"), "30 min");
        assert_eq!(en("۲ ساعته"), "2-hour");
        assert_eq!(en("۱۰ روزه"), "10-day");
        assert_eq!(en("۲ هفته"), "2-week");
        assert_eq!(en("هفتگی Grok"), "Weekly · Grok");
        assert_eq!(en("اعتبار USD"), "USD balance");
        assert_eq!(en("باقی‌مانده: 12.50 USD"), "Remaining: 12.50 USD");
    }

    #[test]
    fn neutral_text_is_left_alone() {
        assert_eq!(en("Gemini Models"), "Gemini Models");
        assert_eq!(en("Grok Build"), "Grok Build");
        assert_eq!(en("OpenCode Go"), "OpenCode Go");
    }

    #[test]
    fn latin_digits_converts_both_scripts() {
        assert_eq!(latin_digits("۱۲۳۴۵۶۷۸۹۰"), "1234567890");
        assert_eq!(latin_digits("٤٢"), "42");
        assert_eq!(latin_digits("abc 5"), "abc 5");
    }
}
