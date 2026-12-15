// Ported from `packages/sdk/tests/moderation-profile-link.test.ts` in bluesky-social/bsky
// (https://github.com/bluesky-social/bsky/pull/75).
use super::{FAKE_CID, assert_ui, label, profile_view_basic};
use crate::moderation::Moderator;
use crate::moderation::decision::DecisionContext;
use crate::moderation::types::*;
use crate::moderation::util::interpret_label_value_definition;
use atrium_api::app::bsky::actor::defs::{
    ProfileLinkView, ProfileLinkViewData, ProfileViewDetailed, ProfileViewDetailedData,
};
use atrium_api::com::atproto::label::defs::{Label, LabelValueDefinitionData};
use atrium_api::types::string::Did;
use std::collections::HashMap;

const LABELER_DID: &str = "did:web:labeler.test";
const OWNER_DID: &str = "did:web:bob.test";
const VIEWER_DID: &str = "did:web:alice.test";
const LINK_URI: &str = "at://did:web:bob.test/app.bsky.actor.link/3m2lp5zsc7422";
const HANDLE_LINK_URI: &str = "at://bob.test/app.bsky.actor.link/3m2lp5zsc7422";

/// The moderation preferences of the upstream `makeOpts()`.
fn prefs() -> ModerationPrefs {
    ModerationPrefs {
        adult_content_enabled: true,
        labels: HashMap::from_iter([(String::from("porn"), LabelPreference::Hide)]),
        labelers: vec![labeler(HashMap::new())],
        muted_words: Vec::new(),
        hidden_posts: Vec::new(),
    }
}

fn labeler(labels: HashMap<String, LabelPreference>) -> ModerationPrefsLabeler {
    ModerationPrefsLabeler {
        did: LABELER_DID.parse().expect("invalid did"),
        labels,
        is_default_labeler: false,
    }
}

fn moderator(user_did: Option<&str>, prefs: ModerationPrefs) -> Moderator {
    Moderator::new(user_did.map(|did| did.parse().expect("invalid did")), prefs, HashMap::new())
}

fn link_view(labels: Option<Vec<Label>>) -> ProfileLinkView {
    ProfileLinkViewData {
        cid: FAKE_CID.parse().expect("invalid cid"),
        icon: None,
        labels,
        title: Some(String::from("Example")),
        uri: String::from(LINK_URI),
        url: String::from("https://example.com/destination"),
    }
    .into()
}

fn profile_view_detailed(links: Option<Vec<ProfileLinkView>>) -> ProfileViewDetailed {
    ProfileViewDetailedData {
        associated: None,
        avatar: None,
        banner: None,
        created_at: None,
        debug: None,
        description: None,
        did: OWNER_DID.parse().expect("invalid did"),
        display_name: Some(String::from("Bob")),
        followers_count: None,
        follows_count: None,
        handle: "bob.test".parse().expect("invalid handle"),
        indexed_at: None,
        joined_via_starter_pack: None,
        labels: None,
        links,
        pinned_post: None,
        posts_count: None,
        pronouns: None,
        status: None,
        verification: None,
        viewer: None,
        website: None,
    }
    .into()
}

fn label_cause(cause: &ModerationCause) -> &ModerationCauseLabel {
    match cause {
        ModerationCause::Label(label) => label,
        _ => panic!("expected a label cause, got {cause:?}"),
    }
}

fn is_labeler_source(source: &ModerationCauseSource, did: &str) -> bool {
    matches!(source, ModerationCauseSource::Labeler(labeler) if labeler.as_str() == did)
}

#[test]
fn no_causes_and_record_owner_without_labels() {
    for labels in [None, Some(Vec::new())] {
        let res =
            moderator(Some(VIEWER_DID), prefs()).moderate_profile_link(&link_view(labels.clone()));
        assert!(res.causes().is_empty(), "labels: {labels:?}");
        assert_eq!(res.did().map(Did::as_str), Some(OWNER_DID), "labels: {labels:?}");
        assert!(!res.is_me(), "labels: {labels:?}");
    }
}

#[test]
fn content_label_from_subscribed_labeler_blurs_content_view() {
    let res = moderator(Some(VIEWER_DID), prefs())
        .moderate_profile_link(&link_view(Some(vec![label(LABELER_DID, LINK_URI, "!warn")])));
    assert_eq!(res.causes().len(), 1);
    let cause = label_cause(&res.causes()[0]);
    assert_eq!(cause.target, LabelTarget::Content);
    assert!(is_labeler_source(&cause.source, LABELER_DID), "source: {:?}", cause.source);
    assert!(res.ui(DecisionContext::ContentView).blur());
    assert!(!res.ui(DecisionContext::ContentMedia).blur());
}

#[test]
fn media_label_from_subscribed_labeler_blurs_content_media() {
    let res = moderator(Some(VIEWER_DID), prefs())
        .moderate_profile_link(&link_view(Some(vec![label(LABELER_DID, LINK_URI, "porn")])));
    assert_eq!(label_cause(&res.causes()[0]).target, LabelTarget::Content);
    assert!(res.ui(DecisionContext::ContentMedia).blur());
    assert!(!res.ui(DecisionContext::ContentView).blur());
}

#[test]
fn ignores_labels_from_unsubscribed_labelers() {
    let link = link_view(Some(vec![label("did:web:unknown.test", LINK_URI, "porn")]));
    let res = moderator(Some(VIEWER_DID), prefs()).moderate_profile_link(&link);
    assert!(res.causes().is_empty());
}

#[test]
fn applies_owner_self_labels_without_subscription() {
    let res = moderator(Some(VIEWER_DID), prefs())
        .moderate_profile_link(&link_view(Some(vec![label(OWNER_DID, LINK_URI, "porn")])));
    assert_eq!(res.did().map(Did::as_str), Some(OWNER_DID));
    assert!(!res.is_me());
    assert_eq!(res.causes().len(), 1);
    let cause = label_cause(&res.causes()[0]);
    assert!(matches!(cause.source, ModerationCauseSource::User), "source: {:?}", cause.source);
    assert!(res.ui(DecisionContext::ContentMedia).blur());
}

#[test]
fn does_not_apply_labels_from_other_unsubscribed_accounts_as_self_labels() {
    let res = moderator(Some(VIEWER_DID), prefs())
        .moderate_profile_link(&link_view(Some(vec![label(VIEWER_DID, LINK_URI, "porn")])));
    assert!(res.causes().is_empty());
}

#[test]
fn recognizes_when_viewer_owns_link_record() {
    let res = moderator(Some(OWNER_DID), prefs())
        .moderate_profile_link(&link_view(Some(vec![label(OWNER_DID, LINK_URI, "porn")])));
    assert_eq!(res.did().map(Did::as_str), Some(OWNER_DID));
    assert!(res.is_me());
    assert!(!res.ui(DecisionContext::ContentList).filter());
}

#[test]
fn derives_ownership_from_record_uri_not_destination_url() {
    let mut link = link_view(Some(vec![label(VIEWER_DID, LINK_URI, "porn")]));
    link.url = format!("https://example.com/{VIEWER_DID}");
    let res = moderator(Some(VIEWER_DID), prefs()).moderate_profile_link(&link);
    assert_eq!(res.did().map(Did::as_str), Some(OWNER_DID));
    assert!(!res.is_me());
}

#[test]
fn does_not_treat_handle_based_record_uri_as_owner_did() {
    // Upstream gives the second label `src: 'bob.test'`, the handle in the URI. A label's `src`
    // is a `Did` in Rust, so this uses the DID of the account that the handle stands for. It
    // also uses `porn` instead of upstream's `!warn`: an owner can't self-apply `!warn`, so that
    // label would be dropped even if the handle were wrongly resolved to this owner, and the
    // cause count below could not catch it.
    let mut link = link_view(Some(vec![
        label(LABELER_DID, HANDLE_LINK_URI, "porn"),
        label(OWNER_DID, HANDLE_LINK_URI, "porn"),
    ]));
    link.uri = String::from(HANDLE_LINK_URI);
    let res = moderator(Some(VIEWER_DID), prefs()).moderate_profile_link(&link);
    assert_eq!(res.did(), None);
    assert!(!res.is_me());
    assert_eq!(res.causes().len(), 1);
    let cause = label_cause(&res.causes()[0]);
    assert!(is_labeler_source(&cause.source, LABELER_DID), "source: {:?}", cause.source);
    assert!(res.ui(DecisionContext::ContentMedia).blur());
}

mod label_preferences {
    use super::*;

    fn subject() -> ProfileLinkView {
        link_view(Some(vec![label(LABELER_DID, LINK_URI, "porn")]))
    }

    #[test]
    fn hides_media_by_default_for_adult_labels() {
        let res = moderator(Some(VIEWER_DID), prefs()).moderate_profile_link(&subject());
        assert!(res.ui(DecisionContext::ContentMedia).blur());
        assert!(res.ui(DecisionContext::ContentList).filter());
    }

    #[test]
    fn warns_when_global_preference_is_warn() {
        let res = moderator(
            Some(VIEWER_DID),
            ModerationPrefs {
                labels: HashMap::from_iter([(String::from("porn"), LabelPreference::Warn)]),
                ..prefs()
            },
        )
        .moderate_profile_link(&subject());
        assert!(res.ui(DecisionContext::ContentMedia).blur());
        assert!(!res.ui(DecisionContext::ContentList).filter());
    }

    #[test]
    fn ignores_label_when_global_preference_is_ignore() {
        let res = moderator(
            Some(VIEWER_DID),
            ModerationPrefs {
                labels: HashMap::from_iter([(String::from("porn"), LabelPreference::Ignore)]),
                ..prefs()
            },
        )
        .moderate_profile_link(&subject());
        assert!(res.causes().is_empty());
        assert!(!res.ui(DecisionContext::ContentMedia).blur());
    }

    #[test]
    fn prefers_per_labeler_preference_over_global() {
        let res = moderator(
            Some(VIEWER_DID),
            ModerationPrefs {
                labels: HashMap::from_iter([(String::from("porn"), LabelPreference::Hide)]),
                labelers: vec![labeler(HashMap::from_iter([(
                    String::from("porn"),
                    LabelPreference::Ignore,
                )]))],
                ..prefs()
            },
        )
        .moderate_profile_link(&subject());
        assert!(res.causes().is_empty());
    }

    #[test]
    fn hides_adult_labels_regardless_of_preference_when_adult_content_disabled() {
        let res = moderator(
            Some(VIEWER_DID),
            ModerationPrefs {
                adult_content_enabled: false,
                labels: HashMap::from_iter([(String::from("porn"), LabelPreference::Ignore)]),
                ..prefs()
            },
        )
        .moderate_profile_link(&subject());
        assert!(res.ui(DecisionContext::ContentMedia).blur());
        assert!(res.ui(DecisionContext::ContentMedia).no_override);
        assert!(res.ui(DecisionContext::ContentList).filter());
    }

    #[test]
    fn uses_custom_content_label_definitions() {
        let custom = interpret_label_value_definition(
            &LabelValueDefinitionData {
                adult_only: None,
                blurs: String::from("content"),
                default_setting: Some(String::from("warn")),
                identifier: String::from("custom"),
                locales: Vec::new(),
                severity: String::from("alert"),
            }
            .into(),
            Some(LABELER_DID.parse().expect("invalid did")),
        )
        .expect("invalid label value definition");
        let link = link_view(Some(vec![label(LABELER_DID, LINK_URI, "custom")]));
        let res = Moderator::new(
            Some(VIEWER_DID.parse().expect("invalid did")),
            prefs(),
            HashMap::from_iter([(LABELER_DID.parse().expect("invalid did"), vec![custom])]),
        )
        .moderate_profile_link(&link);
        assert_eq!(res.causes().len(), 1);
        assert_eq!(label_cause(&res.causes()[0]).label_def.identifier, "custom");
        // blurs=content, severity=alert: blurred in lists, alert when viewed
        assert!(res.ui(DecisionContext::ContentList).blur());
        assert!(!res.ui(DecisionContext::ContentView).blur());
        assert!(res.ui(DecisionContext::ContentView).alert());
        assert!(!res.ui(DecisionContext::ContentMedia).blur());
    }
}

#[test]
fn does_not_affect_profile_ui_contexts() {
    let res = moderator(Some(VIEWER_DID), prefs()).moderate_profile_link(&link_view(Some(vec![
        label(LABELER_DID, LINK_URI, "!warn"),
        label(LABELER_DID, LINK_URI, "porn"),
    ])));
    for context in [
        DecisionContext::ProfileList,
        DecisionContext::ProfileView,
        DecisionContext::Avatar,
        DecisionContext::Banner,
        DecisionContext::DisplayName,
    ] {
        assert_ui(&res, &[], context);
    }
}

#[test]
fn is_independent_of_owner_profile_moderation_decision() {
    let moderator = moderator(Some(VIEWER_DID), prefs());
    let profile = SubjectProfile::from(profile_view_basic(
        "bob.test",
        Some("Bob"),
        Some(vec![label(LABELER_DID, OWNER_DID, "!hide")]),
    ));
    let profile_res = moderator.moderate_profile(&profile);
    // Unlike upstream's, this link has a label of its own, so its decision must hold exactly that
    // cause and none of the profile's.
    let link = link_view(Some(vec![label(LABELER_DID, LINK_URI, "!warn")]));
    let link_res = moderator.moderate_profile_link(&link);
    assert!(!profile_res.causes().is_empty());
    assert_eq!(link_res.causes().len(), 1);
    assert_eq!(label_cause(&link_res.causes()[0]).label.val, "!warn");
}

// Not in the upstream tests: a URI without an owner DID must not panic or make a logged-out
// viewer the owner (`None == None`). Apart from the handle-based URI, upstream throws on these.
#[test]
fn no_owner_without_did_based_record_uri() {
    for uri in [
        HANDLE_LINK_URI,
        "https://example.com/destination",
        "https://did:web:bob.test/app.bsky.actor.link/3m2lp5zsc7422",
        "at:",
        "at:/\u{e9}",
    ] {
        let mut link = link_view(Some(vec![label(OWNER_DID, uri, "porn")]));
        link.uri = String::from(uri);
        let res = moderator(None, prefs()).moderate_profile_link(&link);
        assert_eq!(res.did(), None, "uri: {uri}");
        assert!(!res.is_me(), "uri: {uri}");
        assert!(res.causes().is_empty(), "uri: {uri}");
    }
}

// Not in the upstream tests: as with upstream's `AtUri`, the record URI's scheme may be in any
// case or left out.
#[test]
fn takes_owner_from_record_uri_with_any_case_or_no_scheme() {
    for uri in [
        "AT://did:web:bob.test/app.bsky.actor.link/3m2lp5zsc7422",
        "At://did:web:bob.test/app.bsky.actor.link/3m2lp5zsc7422",
        "did:web:bob.test/app.bsky.actor.link/3m2lp5zsc7422",
    ] {
        let mut link = link_view(Some(vec![label(OWNER_DID, uri, "porn")]));
        link.uri = String::from(uri);
        let res = moderator(Some(OWNER_DID), prefs()).moderate_profile_link(&link);
        assert_eq!(res.did().map(Did::as_str), Some(OWNER_DID), "uri: {uri}");
        assert!(res.is_me(), "uri: {uri}");
        assert_eq!(res.causes().len(), 1, "uri: {uri}");
    }
}

// Not in the upstream tests: as documented upstream, `moderate_profile` leaves link labels out.
#[test]
fn moderate_profile_leaves_link_labels_out() {
    let moderator = moderator(Some(VIEWER_DID), prefs());
    let link = link_view(Some(vec![
        label(LABELER_DID, LINK_URI, "!warn"),
        label(LABELER_DID, LINK_URI, "porn"),
    ]));
    let profile = profile_view_detailed(Some(vec![link.clone()]));
    assert!(moderator.moderate_profile(&profile.into()).causes().is_empty());
    assert_eq!(moderator.moderate_profile_link(&link).causes().len(), 2);
}
