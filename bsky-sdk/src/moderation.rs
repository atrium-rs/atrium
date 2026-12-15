//! Moderation module for working with Bluesky's moderation.
pub mod decision;
mod error;
mod labels;
pub mod mutewords;
mod subjects;
mod types;
pub mod ui;
pub mod util;

use self::decision::ModerationDecision;
pub use self::error::{Error, Result};
pub use self::types::*;
use atrium_api::app::bsky::actor::defs::ProfileLinkView;
use atrium_api::types::string::Did;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A moderator for the different kinds of content on the Bluesky network.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moderator {
    user_did: Option<Did>,
    prefs: ModerationPrefs,
    label_defs: HashMap<Did, Vec<InterpretedLabelValueDefinition>>,
}

impl Moderator {
    /// Create a new moderator.
    pub fn new(
        user_did: Option<Did>,
        prefs: ModerationPrefs,
        label_defs: HashMap<Did, Vec<InterpretedLabelValueDefinition>>,
    ) -> Self {
        Self { user_did, prefs, label_defs }
    }
    /// Calculate the moderation decision for an account profile.
    pub fn moderate_profile(&self, profile: &SubjectProfile) -> ModerationDecision {
        ModerationDecision::merge(&[self.decide_account(profile), self.decide_profile(profile)])
    }
    /// Calculate the moderation decision for a post.
    pub fn moderate_post(&self, post: &SubjectPost) -> ModerationDecision {
        self.decide_post(post)
    }
    /// Calculate the moderation decision for a notification.
    pub fn moderate_notification(&self, notification: &SubjectNotification) -> ModerationDecision {
        self.decide_notification(notification)
    }
    /// Calculate the moderation decision for a feed generator.
    pub fn moderate_feed_generator(
        &self,
        feed_generator: &SubjectFeedGenerator,
    ) -> ModerationDecision {
        self.decide_feed_generator(feed_generator)
    }
    /// Calculate the moderation decision for a user list.
    pub fn moderate_user_list(&self, user_list: &SubjectUserList) -> ModerationDecision {
        self.decide_user_list(user_list)
    }
    /// Calculate the moderation decision for a profile link, one of the
    /// [`links`](atrium_api::app::bsky::actor::defs::ProfileViewDetailedData::links) of a
    /// detailed profile.
    ///
    /// Moderate each link separately, in addition to (not instead of) the decision for the
    /// profile itself from [`moderate_profile`](Self::moderate_profile):
    ///
    /// - Moderation is label-only. The link's labels are applied as content labels, so use the
    ///   `Content*` contexts of [`DecisionContext`](decision::DecisionContext):
    ///   [`ContentView`](decision::DecisionContext::ContentView) for the link itself and
    ///   [`ContentMedia`](decision::DecisionContext::ContentMedia) for its icon.
    /// - The decision does not include the owner's account or profile labels, blocks, mutes or
    ///   muted words, and [`moderate_profile`](Self::moderate_profile) does not include link
    ///   labels. Where your UI needs both, combine the [`ui`](ModerationDecision::ui) results
    ///   of the two decisions yourself.
    /// - The owner is the DID in the link record's `uri` (never the destination `url` or a
    ///   label's source). This lets the owner's self-labels apply, and marks the decision as the
    ///   viewer's own when they own the link. If the `uri` is handle-based, no owner is set, but
    ///   labels from subscribed labelers still apply.
    ///
    /// # Example
    ///
    /// ```
    /// use bsky_sdk::api::app::bsky::actor::defs::ProfileViewDetailed;
    /// use bsky_sdk::moderation::Moderator;
    /// use bsky_sdk::moderation::decision::DecisionContext;
    ///
    /// fn render_links(moderator: &Moderator, profile: &ProfileViewDetailed) {
    ///     for link in profile.links.iter().flatten() {
    ///         let decision = moderator.moderate_profile_link(link);
    ///         if decision.ui(DecisionContext::ContentView).blur() {
    ///             // cover the link, explaining why with the causes in `blurs`
    ///         }
    ///         if decision.ui(DecisionContext::ContentMedia).blur() {
    ///             // cover the link's icon, explaining why with the causes in `blurs`
    ///         }
    ///     }
    /// }
    /// ```
    pub fn moderate_profile_link(&self, link: &ProfileLinkView) -> ModerationDecision {
        self.decide_profile_link(link)
    }
}

#[cfg(test)]
mod tests;
