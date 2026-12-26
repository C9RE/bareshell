//! Login codes in a notification: finds the code in the text, so the pop-up can offer to copy it. Pure and local: the
//! text is looked at once, in memory, and nothing here keeps or sends it.

/// Phrases that say outright that the text carries a login code.
const PHRASES: &[&str] = &[
    "verification code", "security code", "login code", "log-in code", "log in code", "sign-in code", "sign in code", "signin code",
    "one-time code", "one time code", "one-time pass", "one time pass", "single-use code", "otp", "passcode", "2fa code", "two-factor code",
    "authentication code", "access code", "confirmation code", "temporary code",
    "código de verificación", "código de seguridad", "código de acceso", "código de verificação", "código de segurança", "código de acesso",
    "code de vérification", "code de sécurité", "code de connexion", "bestätigungscode", "sicherheitscode", "anmeldecode", "doğrulama kodu",
    "ověřovací kód", "код подтверждения", "код доступа", "код для входа", "код підтвердження", "код входу", "验证码", "校验码", "驗證碼",
    "認証コード", "確認コード", "인증번호", "인증 코드", "인증코드",
];
/// The bare word for a code: it only counts right beside the digits ("your code is 123456").
const WORDS: &[&str] = &["code", "código", "codice", "kodu", "kod", "kód", "код", "コード", "코드"];
/// "exit code 1234", "Claude Code 2500": a code, but not one to log in with.
const OTHER: &[&str] = &[
    "exit", "error", "status", "zip", "post", "postal", "area", "promo", "discount", "voucher", "coupon", "gift", "qr", "bar", "claude", "studio",
    "source", "country", "product", "item", "order", "tracking", "colour", "color", "sort", "referral", "invite",
];
/// What may stand between the word and the digits.
const LINKS: &[&str] = &["", ":", "is", "is:", "-", "=", "es", "es:", "é", "é:", "est", "est :", "est:", "ist", "ist:", "lautet", "lautet:", "is -", "は", "は:", "：", "是", "是:", "- это", "—"];
/// What may follow the digits when there is no word before them ("123456 is your …", "use 123456 to log in").
const AFTER: &[&str] = &["is your ", "to log in", "to login", "to sign in", "to verify", "to confirm your", "to finish signing", "as your ", "es tu ", "es su ", "é o seu ", "est votre ", "ist dein ", "ist ihr "];

/// How far, in characters, a phrase and its digits may be from each other.
const NEAR: usize = 80;

struct Cand { from: usize, to: usize, code: String, plain: bool }

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c) // one for one, so positions stay the same
}

/// Everything in the text shaped like a code: 4 to 8 digits, "123 456", "123-456", or 5 to 8 capitals and digits.
fn candidates(s: &[char]) -> Vec<Cand> {
    let at = |i: usize| s.get(i).copied().unwrap_or(' ');
    let before = |i: usize| if i == 0 { ' ' } else { at(i - 1) };
    let mut runs = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let from = i;
        while i < s.len() && s[i].is_ascii_alphanumeric() { i += 1; }
        if i > from { runs.push((from, i)); } else { i += 1; }
    }
    let digits = |r: (usize, usize)| s[r.0..r.1].iter().all(char::is_ascii_digit);
    // digits go on across the sign: a date, a time, a sum, a phone or card number
    let joined = |r: (usize, usize)| {
        let sign = |c: char| matches!(c, '.' | ',' | ':' | '/' | '-');
        (sign(before(r.0)) && r.0 >= 2 && at(r.0 - 2).is_ascii_digit()) || (sign(at(r.1)) && at(r.1 + 1).is_ascii_digit())
    };
    let money = |r: (usize, usize)| matches!(before(r.0), '+' | '$' | '£' | '€' | '¥' | '₹' | '#' | '*' | '•' | '_') || matches!(at(r.1), '%' | '$' | '£' | '€' | '¥' | '₹' | '*' | '_');
    let mut out = Vec::new();
    let mut k = 0;
    while k < runs.len() {
        let r = runs[k];
        let len = r.1 - r.0;
        // two groups of three: "123 456"; a third group is a longer number
        if let Some(&n) = runs.get(k + 1) {
            let pair = |a: (usize, usize), b: (usize, usize)| b.0 == a.1 + 1 && matches!(at(a.1), ' ' | '-' | '\u{a0}') && digits(a) && digits(b);
            if len == 3 && n.1 - n.0 == 3 && pair(r, n) {
                let more = runs.get(k + 2).is_some_and(|&m| pair(n, m)) || (k > 0 && pair(runs[k - 1], r));
                if !more && !money(r) && !money(n) {
                    out.push(Cand { from: r.0, to: n.1, code: s[r.0..r.1].iter().chain(&s[n.0..n.1]).collect(), plain: true });
                }
                k += 2;
                continue;
            }
        }
        k += 1;
        if joined(r) || money(r) { continue; }
        let code: String = s[r.0..r.1].iter().collect();
        if digits(r) {
            if (4..=8).contains(&len) { out.push(Cand { from: r.0, to: r.1, code, plain: true }); }
        } else if (5..=8).contains(&len) && !code.bytes().any(|b| b.is_ascii_lowercase()) && code.bytes().filter(u8::is_ascii_digit).count() >= 2 {
            out.push(Cand { from: r.0, to: r.1, code, plain: false });
        }
    }
    out
}

/// Where `word` stands in `s`, as a word of its own when it is written in letters with spaces between words.
fn places(s: &[char], word: &str) -> Vec<(usize, usize)> {
    let w: Vec<char> = word.chars().collect();
    let spaced = |c: char| c.is_alphanumeric() && (c as u32) < 0x2E80;
    (0..(s.len() + 1).saturating_sub(w.len()))
        .filter(|&i| s[i..i + w.len()] == w[..])
        .map(|i| (i, i + w.len()))
        .filter(|&(a, b)| !spaced(w[0]) || (a == 0 || !spaced(s[a - 1])) && (b == s.len() || !spaced(s[b])))
        .collect()
}

/// The word right before `at` ("exit" for "exit code").
fn word_before(s: &[char], at: usize) -> String {
    let end = s[..at].iter().rposition(|c| c.is_alphanumeric()).map_or(0, |i| i + 1);
    let from = s[..end].iter().rposition(|c| !c.is_alphanumeric()).map_or(0, |i| i + 1);
    s[from..end].iter().collect()
}

/// The login code in a notification's text, without its spaces and dashes, or None.
pub(crate) fn find(text: &str) -> Option<String> {
    let s: Vec<char> = text.chars().take(1000).collect();
    let low: Vec<char> = s.iter().map(|&c| lower(c)).collect();
    let cands = candidates(&s);
    if cands.is_empty() { return None; }
    let other = |a: usize| OTHER.contains(&word_before(&low, a).as_str());
    let words: Vec<_> = WORDS.iter().flat_map(|w| places(&low, w)).filter(|&(a, _)| !other(a)).collect();
    let phrases: Vec<_> = PHRASES.iter().flat_map(|w| places(&low, w)).collect();
    // 1: the word or the phrase and the digits side by side
    let beside = |c: &Cand| words.iter().chain(&phrases).any(|&(_, b)| {
        b <= c.from && c.from - b <= 12 && {
            let gap: String = low[b..c.from].iter().collect();
            LINKS.contains(&gap.trim()) || matches!(gap.trim(), "g-" | ": g-" | "is g-" | "is: g-")
        }
    });
    if let Some(c) = cands.iter().find(|c| beside(c)) { return Some(c.code.clone()); }
    let year = |c: &Cand| c.code.len() == 4 && matches!(&c.code[..2], "19" | "20");
    let ending = |c: &Cand| matches!(word_before(&low, c.from).as_str(), "ending" | "in" | "card" | "account" | "order" | "call" | "text" | "to");
    let loose: Vec<&Cand> = cands.iter().filter(|c| c.plain && !year(c) && !ending(c)).collect();
    // 2: "123456 is your Google verification code", "use 123456 to log in"
    let said = |c: &Cand| {
        let rest: String = low[c.to..].iter().take(60).collect();
        let rest = rest.trim_start();
        AFTER.iter().any(|a| rest.starts_with(a)) && (rest.starts_with("to ") || words.iter().chain(&phrases).any(|&(a, _)| a >= c.to && a - c.to <= 60))
    };
    if let Some(c) = loose.iter().find(|c| said(c)) { return Some(c.code.clone()); }
    // 3: a phrase somewhere near
    let away = |c: &Cand| phrases.iter().map(|&(a, b)| if b <= c.from { c.from - b } else { a.saturating_sub(c.to) }).min();
    loose.iter().filter_map(|c| away(c).filter(|&d| d <= NEAR).map(|d| (d, c))).min_by_key(|x| x.0).map(|(_, c)| c.code.clone())
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn finds_the_codes_people_get() {
        for (text, code) in [
            ("G-123456 is your Google verification code.", "123456"),
            ("Your Discord verification code is: 482913", "482913"),
            ("Your code is 0417. Don't share it.", "0417"),
            ("Use 739 201 to log in to Bank", "739201"),
            ("Your login code: 123-456", "123456"),
            ("Steam Guard code: X7K9P", "X7K9P"),
            ("Enter 55102938 to verify your email", "55102938"),
            ("Barclays: never share this one-time passcode with anyone. For a payment of £25.99 to Shop, 482016", "482016"),
            ("Security code for the card ending 4417: 902113. Expires at 14:35", "902113"),
            ("Tu código de verificación es 334455", "334455"),
            ("【淘宝】验证码 889911，请勿泄露", "889911"),
            ("Ihr Bestätigungscode lautet: 771204", "771204"),
            ("Код подтверждения: 5512", "5512"),
            ("Your code is 2024", "2024"),
        ] {
            assert_eq!(find(text).as_deref(), Some(code), "{text}");
        }
    }

    #[test]
    fn leaves_everything_else_alone() {
        for text in [
            "Lunch at 12:30?",
            "Your parcel 12345678 is out for delivery",
            "Build failed: exit code 1234",
            "Claude Code 2500 tests passed",
            "Meeting moved to 24/12/2026",
            "Use promo code 20262 for 20% off",
            "Order #123456 has shipped",
            "Call 020 7946 0958 now",
            "You paid £1234 at Tesco",
            "hotpot for 1234 people",
            "New login from Chrome in 2026",
            "Your verification code expired",
            "Your postcode 12345 was updated",
            "Security code sent to the number ending in 4417",
            "",
        ] {
            assert_eq!(find(text), None, "{text}");
        }
    }
}
