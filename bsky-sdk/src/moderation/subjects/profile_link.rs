use super::super::Moderator;
use super::super::decision::ModerationDecision;
use super::super::types::LabelTarget;
use atrium_api::app::bsky::actor::defs::ProfileLinkView;
use atrium_api::types::string::Did;

impl Moderator {
    pub(crate) fn decide_profile_link(&self, subject: &ProfileLinkView) -> ModerationDecision {
        let mut acc = ModerationDecision::new();
        // A link view carries no owner profile. The repo that holds the link record is the
        // owner, so derive it from the record URI (never from the destination URL or a label's
        // source).
        if let Some(did) = owner_did(&subject.uri) {
            acc.set_did(did.clone());
            acc.set_is_me(self.user_did.as_ref() == Some(&did));
        }
        if let Some(labels) = &subject.labels {
            for label in labels {
                acc.add_label(LabelTarget::Content, label, self);
            }
        }
        acc
    }
}

/// Returns the DID of the repo named by an `at://<did>/<collection>/<rkey>` URI.
///
/// As with upstream's `AtUri`, the `at://` scheme may be in any case or left out. Only the
/// authority is checked: `None` means it is a handle or not a valid DID.
fn owner_did(uri: &str) -> Option<Did> {
    const SCHEME: &str = "at://";
    let rest = match uri.split_at_checked(SCHEME.len()) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case(SCHEME) => rest,
        _ => uri,
    };
    rest.split(['/', '?', '#']).next()?.parse().ok()
}
