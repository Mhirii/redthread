use jiff::Timestamp;
use redthread_analysis::{SlaError, read_slas};
use redthread_core::{CampaignId, ProjectId, Role, RunId, RunKind, Slas, clean_name};
use redthread_storage::{CampaignRow, RunFiles, RunRow};

use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug, PartialEq, Eq)]
pub struct Campaign {
    pub id: CampaignId,
    pub project: ProjectId,
    pub name: String,
    /// Empty without limits, and for a viewer, who may not know them.
    pub sla: Option<CampaignSla>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CampaignSla {
    pub rules: Slas,
    /// Whether a person said that they fit. Until then they count as not set.
    pub confirmed: bool,
    /// The campaign they were copied from, until a person confirms them.
    pub from: Option<String>,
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

fn read(row: CampaignRow, role: Role) -> Campaign {
    let confirmed = row.slas_confirmed;
    let from = row.slas_from.filter(|_| !confirmed);
    let slas = row.slas.filter(|_| role.includes(Role::Edit));
    Campaign {
        id: row.id,
        project: row.project,
        name: row.name,
        sla: slas.map(|rules| CampaignSla {
            rules,
            confirmed,
            from,
        }),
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
        let project = self
            .require_project_role(context, found.project, needed)
            .await?;
        Ok(read(found, project.role))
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
        let role = self
            .require_project_role(context, project, Role::View)
            .await?
            .role;
        let rows = self.store.campaigns(project).await?;
        Ok(rows.into_iter().map(|row| read(row, role)).collect())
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
        let created = read(row.ok_or(ServiceError::NotFound)?, Role::Edit);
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
        Ok(read(row.ok_or(ServiceError::NotFound)?, Role::Edit))
    }

    /// Saves the limits of all runs of a campaign. From then on they count.
    pub async fn set_sla(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        rules: &Slas,
    ) -> Result<Campaign> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        // Postgres can't store a zero character.
        let broken = |name: &String| name.trim().is_empty() || name.contains('\0');
        if rules.is_empty() || rules.overrides.keys().any(broken) {
            return Err(ServiceError::BadLimits);
        }
        let row = self.store.set_slas(campaign, rules).await?;
        tracing::info!(user = %context.user(), %campaign, "limits saved");
        Ok(read(row.ok_or(ServiceError::NotFound)?, Role::Edit))
    }

    /// Turns the YAML of `docs/pipeline.md` into limits, and saves nothing.
    pub async fn read_sla(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        text: &str,
    ) -> Result<Result<Slas, SlaError>> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        Ok(read_slas(text))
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

    /// Gives a run a name and a kind that it doesn't have yet. What is there stays, and so does
    /// the baseline of the campaign: then nothing changes, and the answer is false.
    pub async fn fill_run(
        &self,
        context: &AuthContext,
        run: RunId,
        name: Option<&str>,
        kind: Option<RunKind>,
    ) -> Result<(Run, bool)> {
        self.require_run_role(context, run).await?;
        let name = name.map(clean_name).transpose()?;
        let (row, is_filled) = self
            .store
            .fill_run(run, name, kind)
            .await?
            .ok_or(ServiceError::NotFound)?;
        if is_filled {
            tracing::info!(user = %context.user(), %run, "a run got a name or a kind");
        }
        Ok((row.into(), is_filled))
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
