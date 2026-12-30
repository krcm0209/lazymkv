//! The question for lazymkv's newest release (the installer's design, part 6.6): one request to GitHub, of which only
//! the version is read.

use lazymkv_core::new_version::released;

use crate::lookups::{fetch, PendingReason};
use crate::transport::{user_agent, HttpTransport};

/// GitHub's address for lazymkv's newest release that is a full one. Before the first there is none, and the answer is
/// 404.
pub const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/krcm0209/lazymkv/releases/latest";

/// The version of lazymkv's newest release. GitHub is told this program's name and version, and nothing else of ours.
/// Err is why there is no version, in the words that the lookups have for it.
pub fn latest_release(t: &dyn HttpTransport) -> Result<String, PendingReason> {
    let answer = fetch(t, LATEST_RELEASE_URL, &[("User-Agent", &user_agent())])?;
    match answer.status {
        200 => released(&answer.body).ok_or_else(|| PendingReason::Unparsed("the answer names no version".into())),
        status => Err(PendingReason::Status(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookups::reason_text;
    use crate::recorded::RecordedTransport;
    use crate::transport::TransportError;

    #[test]
    fn github_is_told_the_programs_name_and_version_and_nothing_else() {
        let t = RecordedTransport::new();
        t.answer(LATEST_RELEASE_URL, 200, br#"{"tag_name":"v0.2.0"}"#);
        assert_eq!(latest_release(&t), Ok("0.2.0".to_string()));
        let url = "https://api.github.com/repos/krcm0209/lazymkv/releases/latest".to_string();
        assert_eq!(t.requests(), [(url, vec![("User-Agent".to_string(), user_agent())])]);
    }

    #[test]
    fn an_answer_without_a_version_says_why_in_fixed_words() {
        for (status, body, reason) in [
            (404, r#"{"message":"Not Found"}"#, "HTTP 404"),
            (301, "", "HTTP 301"),
            (403, r#"{"message":"rate limit exceeded for 192.0.2.1"}"#, "HTTP 403"),
            (200, r#"{"tag_name":"soon"}"#, "the answer names no version"),
        ] {
            let t = RecordedTransport::new();
            t.answer(LATEST_RELEASE_URL, status, body.as_bytes());
            assert_eq!(latest_release(&t).map_err(|why| reason_text(&why)), Err(reason.to_string()));
        }
        let t = RecordedTransport::new();
        t.fail(LATEST_RELEASE_URL, TransportError::Timeout);
        assert_eq!(latest_release(&t), Err(PendingReason::Timeout));
    }
}
