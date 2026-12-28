//! What is said about a card, and what happened to it.

use jiff::Timestamp;
use redthread_core::{
    CampaignId, HistoryEntry, Message, MessageId, NodeId, OpError, Role, Target, Viewer,
    check_author, check_message, has_card, history, visible_to,
};
use redthread_storage::StorageError;

use crate::{AuthContext, Result, Service, ServiceError};

impl Service {
    /// Everything that was said about a card, from the oldest. Never for a client.
    pub async fn messages(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        card: NodeId,
    ) -> Result<Vec<Message>> {
        self.require_card(context, campaign, card).await?;
        Ok(self.store.messages(campaign, card).await?)
    }

    /// Says something about a card, and answers with all of it. The same ID a second time says it
    /// once.
    pub async fn say(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        card: NodeId,
        id: MessageId,
        body: String,
    ) -> Result<Vec<Message>> {
        self.require_card(context, campaign, card).await?;
        check_message(&body)?;
        check_author(&context.actor())?;
        self.keep_claim(context, campaign).await?;
        let user = context.user();
        let message = Message {
            id,
            target: Target::Node(card),
            actor: context.actor(),
            at: redthread_core::Timestamp::from_millis(Timestamp::now().as_millisecond()),
            body,
        };
        if !self
            .store
            .add_message(campaign, card, user, &message)
            .await?
        {
            return Err(OpError::IdInUse.into());
        }
        tracing::info!(%user, %campaign, %card, "something was said about a card");
        Ok(self.store.messages(campaign, card).await?)
    }

    /// What happened to a card as far as this person sees it, from the oldest.
    pub async fn card_history(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        card: NodeId,
    ) -> Result<Vec<HistoryEntry>> {
        let project = self
            .require_campaign_role(context, campaign, Role::View)
            .await?
            .project;
        let role = self
            .require_project_role(context, project, Role::View)
            .await?
            .role;
        let viewer = if role == Role::View {
            Viewer::Client
        } else {
            Viewer::Team(context.user())
        };
        let records = self.store.records(campaign).await?;
        // It goes through the whole log.
        let made = tokio::task::spawn_blocking(move || history(&records, viewer, card));
        let made = made.await.map_err(|_| unreadable())?;
        made.map_err(|_| unreadable())?
            .ok_or_else(|| OpError::NotFound.into())
    }

    /// Only for someone who sees this card.
    pub(crate) async fn require_card(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        card: NodeId,
    ) -> Result<()> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let board = self.store.board(campaign).await?;
        let board = visible_to(&board, Viewer::Team(context.user()));
        if has_card(&board, card) {
            Ok(())
        } else {
            Err(OpError::NotFound.into())
        }
    }
}

fn unreadable() -> ServiceError {
    StorageError::Unavailable("a stored change can't be read".to_owned()).into()
}
