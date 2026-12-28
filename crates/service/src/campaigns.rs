use jiff::Timestamp;
use redthread_core::{CampaignId, ProjectId, Role, RunId, RunKind, clean_name};
use redthread_storage::{CampaignRow, RunFiles, RunRow};

use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug, PartialEq, Eq)]
pub struct Campaign {
    pub id: CampaignId,
    pub project: ProjectId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: RunId,
    pub campaign: CampaignId,
    /// Its place in the campaign, starting at 1.
    pub number: i32,
    pub name: Option<String>,
    pub kind: Option<RunKind>,
    pub created_at: Timestamp,
}

impl Run {
    /// Only its name and kind, and its number when it has no name. The number of any other would
    /// tell how many runs there are, so it is the place among those they know, below zero.
    pub(crate) fn for_client(self, at: i32) -> Self {
        Self {
            number: if self.name.is_some() {
                -at
            } else {
                self.number
            },
            created_at: Timestamp::UNIX_EPOCH,
            ..self
        }
    }
}

impl From<CampaignRow> for Campaign {
    fn from(row: CampaignRow) -> Self {
        Self {
            id: row.id,
            project: row.project,
            name: row.name,
        }
    }
}

impl From<RunRow> for Run {
    fn from(row: RunRow) -> Self {
        Self {
            id: row.id,
            campaign: row.campaign,
            number: row.number,
            name: row.name,
            kind: row.kind,
            created_at: row.created_at,
        }
    }
}

impl Service {
    pub(crate) async fn require_campaign_role(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        needed: Role,
    ) -> Result<Campaign> {
        let row = self.store.campaign(campaign).await?;
        let found = row.ok_or(ServiceError::NotFound)?;
        self.require_project_role(context, found.project, needed)
            .await?;
        Ok(found.into())
    }

    /// A viewer may not know that a run exists, so for them a role that is too low also answers
    /// "not found".
    pub(crate) async fn require_run_role(
        &self,
        context: &AuthContext,
        run: RunId,
    ) -> Result<ProjectId> {
        let project = self.store.project_of_run(run).await?;
        let project = project.ok_or(ServiceError::NotFound)?;
        self.hide_unless_editor(context, project).await?;
        Ok(project)
    }

    pub(crate) async fn hide_unless_editor(
        &self,
        context: &AuthContext,
        project: ProjectId,
    ) -> Result<()> {
        match self
            .require_project_role(context, project, Role::Edit)
            .await
        {
            Err(ServiceError::Forbidden) => Err(ServiceError::NotFound),
            other => other.map(drop),
        }
    }

    pub async fn campaigns(
        &self,
        context: &AuthContext,
        project: ProjectId,
    ) -> Result<Vec<Campaign>> {
        self.require_project_role(context, project, Role::View)
            .await?;
        let rows = self.store.campaigns(project).await?;
        Ok(rows.into_iter().map(Campaign::from).collect())
    }

    pub async fn campaign(&self, context: &AuthContext, campaign: CampaignId) -> Result<Campaign> {
        self.require_campaign_role(context, campaign, Role::View)
            .await
    }

    pub async fn create_campaign(
        &self,
        context: &AuthContext,
        project: ProjectId,
        name: &str,
    ) -> Result<Campaign> {
        self.require_project_role(context, project, Role::Edit)
            .await?;
        let name = clean_name(name)?;
        let row = self
            .store
            .add_campaign(project, name, context.user())
            .await?;
        let created = Campaign::from(row.ok_or(ServiceError::NotFound)?);
        tracing::info!(user = %context.user(), campaign = %created.id, "campaign created");
        Ok(created)
    }

    pub async fn rename_campaign(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        name: &str,
    ) -> Result<Campaign> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let name = clean_name(name)?;
        let row = self.store.rename_campaign(campaign, name).await?;
        tracing::info!(user = %context.user(), %campaign, "campaign renamed");
        Ok(row.ok_or(ServiceError::NotFound)?.into())
    }

    /// Only for editors. A client gets the runs of public cards with the board.
    pub async fn runs(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<Vec<(Run, RunFiles)>> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let rows = self.store.runs(campaign).await?;
        Ok(rows
            .into_iter()
            .map(|(run, files)| (run.into(), files))
            .collect())
    }

    pub async fn create_run(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        name: Option<&str>,
        kind: Option<RunKind>,
    ) -> Result<Run> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let name = name.map(clean_name).transpose()?;
        let row = self
            .store
            .add_run(campaign, name, kind, context.user())
            .await?;
        let created = Run::from(row.ok_or(ServiceError::NotFound)?);
        tracing::info!(user = %context.user(), run = %created.id, "run created");
        Ok(created)
    }

    /// Replaces the name and the type of a run.
    pub async fn describe_run(
        &self,
        context: &AuthContext,
        run: RunId,
        name: Option<&str>,
        kind: Option<RunKind>,
    ) -> Result<Run> {
        self.require_run_role(context, run).await?;
        let name = name.map(clean_name).transpose()?;
        let row = self.store.describe_run(run, name, kind).await?;
        Ok(row.ok_or(ServiceError::NotFound)?.into())
    }
}
