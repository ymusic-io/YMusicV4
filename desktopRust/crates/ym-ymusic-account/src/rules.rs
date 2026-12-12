//! The sign-up form's checks. For usernames and emails the same the service applies (`accounts/validate.ts`),
//! so most mistakes are caught before a captcha is spent on them; the service stays the authority. The
//! password's are the only ones it gets: the service sees its hash alone.

use icu_normalizer::ComposingNormalizerBorrowed;

pub const PASSWORD_MIN: usize = 6;
pub const NICKNAME_MIN: usize = 2;
pub const NICKNAME_MAX: usize = 20;
const PASSWORD_MAX: usize = 128;

const RESERVED: [&str; 16] = [
    "admin",
    "administrator",
    "mod",
    "moderator",
    "ymix",
    "ymusic",
    "support",
    "help",
    "system",
    "root",
    "official",
    "staff",
    "team",
    "null",
    "undefined",
    "deleted",
];

const COMMON_PASSWORDS: [&str; 34] = [
    "password",
    "password1",
    "qwerty",
    "qwerty123",
    "qwertyuiop",
    "1234567890",
    "0987654321",
    "abc123",
    "abcd1234",
    "iloveyou",
    "1q2w3e4r",
    "1q2w3e",
    "1qaz2wsx",
    "zxcvbnm",
    "asdfgh",
    "asdfghjkl",
    "123qwe",
    "qwe123",
    "123123",
    "123321",
    "112233",
    "121212",
    "123abc",
    "aa123456",
    "a123456",
    "123456a",
    "admin123",
    "welcome",
    "sayang",
    "bismillah",
    "indonesia",
    "india123",
    "senha123",
    "contraseña",
];

/// `^(?!\.)(?!.*\.\.)[a-z0-9_.]{3,20}(?<!\.)$`
fn username_shape(username: &str) -> bool {
    (3..=20).contains(&username.len())
        && username
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'.')
        && !username.starts_with('.')
        && !username.ends_with('.')
        && !username.contains("..")
}

/// "invalid_username" / "reserved_username", or `None` when the name may be tried.
pub fn username_problem(username: &str) -> Option<&'static str> {
    if !username_shape(username) {
        Some("invalid_username")
    } else if RESERVED.contains(&username.replace(['_', '.'], "").as_str()) {
        Some("reserved_username")
    } else {
        None
    }
}

/// The username a log-in names, or `None` when it names an email: the service reads any login with an @
/// as an address.
pub fn login_username(login: &str) -> Option<String> {
    let login = login.trim().to_lowercase();
    (!login.contains('@')).then_some(login)
}

/// True for 6+ characters that are not one repeated character, a straight run up or down
/// (123456, abcdef, 987654), a top common password, or the username.
pub fn password_acceptable(password: &str, username: Option<&str>) -> bool {
    let lower = password.to_lowercase();
    let code_points: Vec<i64> = lower.chars().map(|character| i64::from(u32::from(character))).collect();
    if code_points.len() < PASSWORD_MIN || password.encode_utf16().count() > PASSWORD_MAX {
        return false;
    }
    let mut steps: Vec<i64> = code_points.windows(2).map(|pair| pair[1] - pair[0]).collect();
    steps.sort_unstable();
    steps.dedup();
    let straight = steps.len() == 1 && (-1..=1).contains(&steps[0]);
    !straight && !COMMON_PASSWORDS.contains(&lower.as_str()) && Some(lower.as_str()) != username
}

/// Java's `\s`: ASCII whitespace, vertical tab included.
fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

/// `^[^\s@]{1,64}@[^\s@.]+(\.[^\s@.]+)+$`
fn email_shape(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else { return false };
    let local_length = local.chars().count();
    let labels: Vec<&str> = domain.split('.').collect();
    (1..=64).contains(&local_length)
        && !local.chars().any(is_space)
        && labels.len() >= 2
        && labels
            .iter()
            .all(|label| !label.is_empty() && !label.chars().any(|character| is_space(character) || character == '@'))
}

/// The trimmed, lowercased address, or `None` when it is not one.
pub fn normalize_email(email: &str) -> Option<String> {
    let normalized = email.trim().to_lowercase();
    (normalized.encode_utf16().count() <= 254 && email_shape(&normalized)).then_some(normalized)
}

/// General category Zs.
fn is_space_separator(character: char) -> bool {
    matches!(character, ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
}

/// What JavaScript's `trim` strips.
fn is_js_whitespace(character: char) -> bool {
    is_space_separator(character)
        || matches!(character, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{2028}' | '\u{2029}' | '\u{FEFF}')
}

/// The nickname as the service keeps it (`accounts/nickname.ts`): NFC, ’ as ', each run of space separators one
/// space, trimmed as JavaScript trims. The Kotlin apps' `normalizeNickname` gives the same string.
pub fn normalize_nickname(nickname: &str) -> String {
    let composed = ComposingNormalizerBorrowed::new_nfc().normalize(nickname).replace('\u{2019}', "'");
    let mut collapsed = String::with_capacity(composed.len());
    let mut in_spaces = false;
    for character in composed.chars() {
        let space = is_space_separator(character);
        if !space {
            collapsed.push(character);
        } else if !in_spaces {
            collapsed.push(' ');
        }
        in_spaces = space;
    }
    collapsed.trim_matches(is_js_whitespace).to_owned()
}

/// In Unicode code points. The only nickname rule checked here; the service judges the rest.
pub fn nickname_length(nickname: &str) -> usize {
    normalize_nickname(nickname).chars().count()
}

pub fn nickname_length_ok(nickname: &str) -> bool {
    (NICKNAME_MIN..=NICKNAME_MAX).contains(&nickname_length(nickname))
}
