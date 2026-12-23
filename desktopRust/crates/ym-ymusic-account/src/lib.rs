//! The app's own username / password account for ymix voting (YMusicV4's `:ymusic-account`): the
//! service client, the signed-in state, the form rules and the slider-captcha protocol.

mod accounts;
mod api;
mod password_hash;
pub mod rules;

pub use accounts::{
    ACCOUNT_KEY, INSTALL_ID_KEY, TOKEN_KEY, YmusicAccountState, YmusicAccounts, capture_unless_environmental,
};
pub use api::{
    CaptchaAnswer, CaptchaChallenge, HttpYmusicAccountApi, KNOWN_REASONS, REFUSAL_PREFIX, SignUpResult,
    SignedInSession, TrackPoint, YmusicAccount, YmusicAccountApi, YmusicAccountError, YmusicAccountRefusal,
    YmusicAccountResult, YmusicDevice,
};
