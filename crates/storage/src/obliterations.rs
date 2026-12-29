//! Banishing projects, bringing them back, and deleting them for good.

use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{CampaignId, ProjectId, Role, UserId, WorkspaceId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::live::tell;
use crate::projects::role;
use crate::{Result, Store, queue};

/// A project that is there or banished, with both roles of the person asking.
#[derive(Debug)]
pub struct KeptProject {
    pub id: ProjectId,
    pub name: String,
    pub workspace: WorkspaceId,
    pub workspace_name: String,
    pub workspace_role: Option<Role>,
    pub project_role: Option<Role>,
    pub banished_at: Option<Timestamp>,
}

type KeptRow = (
    Uuid,
    String,
    Uuid,
    String,
    Option<String>,
    Option<String>,
    Option<Stored>,
);

/// What came of asking to obliterate a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Started,
    WrongName,
    /// It is gone, or about to be.
    Gone,
}

/// How much of a project is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    pub files: i64,
    pub rows: i64,
}

impl Left {
    pub fn is_nothing(self) -> bool {
        self.files == 0 && self.rows == 0
    }
}

#[derive(Debug)]
pub struct ObliterationRow {
    pub is_done: bool,
    /// The last start left something behind.
    pub has_failed: bool,
    pub left: Option<Left>,
}

/// One start of deleting a project.
#[derive(Debug)]
pub struct StartedObliteration {
    /// This one included.
    pub starts: i32,
    /// Every upload in parts that may not be finished, by key and ID.
    pub uploads: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct ContentRow {
    pub campaigns: Vec<CampaignId>,
    pub runs: i64,
    /// Of the uploaded files.
    pub bytes: i64,
}

/// What user `$1` can see of the projects that aren't being obliterated: project `$2`, or all the
/// banished ones.
const KEPT: &str = "SELECT p.id, p.name, w.id, w.name, wr.role, pr.role, p.banished_at
     FROM projects p
     JOIN workspaces w ON w.id = p.workspace_id
     LEFT JOIN workspace_roles wr ON wr.workspace_id = p.workspace_id AND wr.user_id = $1
     LEFT JOIN project_roles pr ON pr.project_id = p.id AND pr.user_id = $1
     WHERE (wr.role IS NOT NULL OR pr.role IS NOT NULL) AND NOT p.obliterating
         AND (p.id = $2 OR $2::uuid IS NULL AND p.banished_at IS NOT NULL)
     ORDER BY p.banished_at, p.name, p.id";

/// The runs of project `$1`.
macro_rules! own_runs {
    () => {
        "(SELECT r.id FROM runs r JOIN campaigns c ON c.id = r.campaign_id WHERE c.project_id = $1)"
    };
}

fn read(
    (id, name, workspace, workspace_name, on_workspace, on_project, banished_at): KeptRow,
) -> Result<KeptProject> {
    Ok(KeptProject {
        id: ProjectId(id.as_u128()),
        name,
        workspace: WorkspaceId(workspace.as_u128()),
        workspace_name,
        workspace_role: role(on_workspace)?,
        project_role: role(on_project)?,
        banished_at: banished_at.map(Stored::to_jiff),
    })
}

/// Makes every open page of the project look again. It finds nothing, and ends.
async fn end_pages(connection: &mut PgConnection, project: Uuid) -> Result<()> {
    let campaigns: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM campaigns WHERE project_id = $1")
        .bind(project)
        .fetch_all(&mut *connection)
        .await?;
    for campaign in campaigns {
        tell(connection, campaign, None).await?;
    }
    Ok(())
}

/// The files and runs of a project, which is how its jobs are named.
async fn named_in_jobs(connection: &mut PgConnection, project: Uuid) -> Result<Vec<Uuid>> {
    Ok(sqlx::query_scalar(concat!(
        "SELECT id FROM runs WHERE id IN ",
        own_runs!(),
        " UNION ALL SELECT id FROM files WHERE run_id IN ",
        own_runs!()
    ))
    .bind(project)
    .fetch_all(connection)
    .await?)
}

/// Hides the project for good and asks for the job. The caller holds the project's row.
async fn ask(connection: &mut PgConnection, project: Uuid, by: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE projects SET obliterating = true, banished_at = coalesce(banished_at, now()),
             banished_by = coalesce(banished_by, $2)
         WHERE id = $1",
    )
    .bind(project)
    .bind(by)
    .execute(&mut *connection)
    .await?;
    sqlx::query("INSERT INTO obliterations (project_id, asked_by) VALUES ($1, $2)")
        .bind(project)
        .bind(by)
        .execute(&mut *connection)
        .await?;
    end_pages(connection, project).await?;
    let project = ProjectId(project.as_u128());
    queue::add_obliteration(connection, project, SignedDuration::ZERO).await
}

// Only those that take a user look at their roles. `service` checks who is asking.
impl Store {
    /// Also when it is banished. `None` once it is being obliterated.
    pub async fn kept_project(
        &self,
        user: UserId,
        project: ProjectId,
    ) -> Result<Option<KeptProject>> {
        sqlx::query_as(KEPT)
            .bind(Uuid::from_u128(user.0))
            .bind(Uuid::from_u128(project.0))
            .fetch_optional(&self.pool)
            .await?
            .map(read)
            .transpose()
    }

    /// The banished projects where this user has a role, or has one on the workspace.
    pub async fn banished_projects(&self, user: UserId) -> Result<Vec<KeptProject>> {
        sqlx::query_as(KEPT)
            .bind(Uuid::from_u128(user.0))
            .bind(None::<Uuid>)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(read)
            .collect()
    }

    /// Hides it from everyone and ends its open pages. False when it is hidden already.
    pub async fn banish_project(&self, project: ProjectId, by: UserId) -> Result<bool> {
        let project = Uuid::from_u128(project.0);
        let mut transaction = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE projects SET banished_at = now(), banished_by = $2
             WHERE id = $1 AND banished_at IS NULL",
        )
        .bind(project)
        .bind(Uuid::from_u128(by.0))
        .execute(&mut *transaction)
        .await?;
        end_pages(&mut transaction, project).await?;
        transaction.commit().await?;
        Ok(done.rows_affected() == 1)
    }

    /// False once it is being obliterated.
    pub async fn bring_back_project(&self, project: ProjectId) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE projects SET banished_at = NULL, banished_by = NULL
             WHERE id = $1 AND NOT obliterating",
        )
        .bind(Uuid::from_u128(project.0))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn project_contents(&self, project: ProjectId) -> Result<ContentRow> {
        let project = Uuid::from_u128(project.0);
        let campaigns: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM campaigns WHERE project_id = $1")
                .bind(project)
                .fetch_all(&self.pool)
                .await?;
        let (runs, bytes) = sqlx::query_as(concat!(
            "SELECT (SELECT count(*) FROM runs WHERE id IN ",
            own_runs!(),
            "), (SELECT coalesce(sum(size), 0)::bigint FROM files
                 WHERE state = 'uploaded' AND run_id IN ",
            own_runs!(),
            ")"
        ))
        .bind(project)
        .fetch_one(&self.pool)
        .await?;
        let campaigns = campaigns.into_iter().map(|id| CampaignId(id.as_u128()));
        Ok(ContentRow {
            campaigns: campaigns.collect(),
            runs,
            bytes,
        })
    }

    /// Hides the project for good, writes the line that stays and asks for the job.
    pub async fn ask_obliteration(
        &self,
        project: ProjectId,
        name: &str,
        by: UserId,
    ) -> Result<Asked> {
        let project = Uuid::from_u128(project.0);
        let mut transaction = self.pool.begin().await?;
        let found: Option<(String, bool)> =
            sqlx::query_as("SELECT name, obliterating FROM projects WHERE id = $1 FOR UPDATE")
                .bind(project)
                .fetch_optional(&mut *transaction)
                .await?;
        match found {
            None | Some((_, true)) => return Ok(Asked::Gone),
            Some((now, _)) if now != name => return Ok(Asked::WrongName),
            Some(_) => {}
        }
        ask(&mut transaction, project, Uuid::from_u128(by.0)).await?;
        transaction.commit().await?;
        Ok(Asked::Started)
    }

    /// Asks for every project that was banished longer ago than this, in the name of the person who
    /// did it, and again for those whose job is gone. Returns how many there were.
    pub async fn ask_overdue_obliterations(&self, after: SignedDuration) -> Result<usize> {
        let mut transaction = self.pool.begin().await?;
        let overdue: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, banished_by FROM projects
             WHERE banished_at < now() - make_interval(secs => $1) AND NOT obliterating
             ORDER BY id FOR UPDATE",
        )
        .bind(after.as_secs_f64())
        .fetch_all(&mut *transaction)
        .await?;
        for (project, by) in &overdue {
            ask(&mut transaction, *project, *by).await?;
        }
        let mut asked = overdue.len();
        let unfinished: Vec<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM obliterations WHERE done_at IS NULL")
                .fetch_all(&mut *transaction)
                .await?;
        for project in unfinished {
            let project = ProjectId(project.as_u128());
            if !queue::has_obliteration(&mut transaction, project).await? {
                queue::add_obliteration(&mut transaction, project, SignedDuration::ZERO).await?;
                asked += 1;
            }
        }
        transaction.commit().await?;
        Ok(asked)
    }

    /// Only for the person who asked.
    pub async fn obliteration(
        &self,
        user: UserId,
        project: ProjectId,
    ) -> Result<Option<ObliterationRow>> {
        let row: Option<(bool, bool, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT done_at IS NOT NULL, failed, files_left, rows_left FROM obliterations
             WHERE project_id = $1 AND asked_by = $2",
        )
        .bind(Uuid::from_u128(project.0))
        .bind(Uuid::from_u128(user.0))
        .fetch_optional(&self.pool)
        .await?;
        Ok(
            row.map(|(is_done, has_failed, files, rows)| ObliterationRow {
                is_done,
                has_failed,
                left: files.zip(rows).map(|(files, rows)| Left { files, rows }),
            }),
        )
    }

    /// Counts the start, and makes sure that no job of the project starts or goes on. `None` when
    /// it is done, or nobody asked for it.
    pub async fn begin_obliteration(
        &self,
        project: ProjectId,
    ) -> Result<Option<StartedObliteration>> {
        let project = Uuid::from_u128(project.0);
        let mut transaction = self.pool.begin().await?;
        let starts: Option<i32> = sqlx::query_scalar(
            "UPDATE obliterations SET starts = starts + 1
             WHERE project_id = $1 AND done_at IS NULL RETURNING starts",
        )
        .bind(project)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(starts) = starts else {
            return Ok(None);
        };
        // A job only works on what waits or is being read, and looks again while it does.
        for stop in [
            concat!(
                "UPDATE files SET reading = 'failed'
                 WHERE reading IN ('waiting', 'reading') AND run_id IN ",
                own_runs!()
            ),
            concat!(
                "UPDATE script_results SET state = 'failed'
                 WHERE state IN ('waiting', 'reading') AND run_id IN ",
                own_runs!()
            ),
            concat!(
                "UPDATE analyses SET state = 'failed'
                 WHERE state IN ('waiting', 'reading') AND run_id IN ",
                own_runs!()
            ),
        ] {
            sqlx::query(stop)
                .bind(project)
                .execute(&mut *transaction)
                .await?;
        }
        let named = named_in_jobs(&mut transaction, project).await?;
        queue::remove_waiting(&mut transaction, &named).await?;
        let uploads = sqlx::query_as(concat!(
            "SELECT object_key, upload_id FROM files
             WHERE state <> 'uploaded' AND run_id IN ",
            own_runs!(),
            " UNION ALL SELECT upload_key, upload_id FROM analyses
             WHERE upload_id IS NOT NULL AND run_id IN ",
            own_runs!()
        ))
        .bind(project)
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Some(StartedObliteration { starts, uploads }))
    }

    /// Whether a worker still has a job of the project.
    pub async fn has_running_jobs(&self, project: ProjectId) -> Result<bool> {
        let mut connection = self.pool.acquire().await?;
        let named = named_in_jobs(&mut connection, Uuid::from_u128(project.0)).await?;
        queue::has_running(&mut connection, &named).await
    }

    /// Deletes the waiting jobs of the project and all its rows. One that nobody asked for stays as
    /// it is.
    pub async fn delete_project(&self, project: ProjectId) -> Result<()> {
        let project = Uuid::from_u128(project.0);
        let mut transaction = self.pool.begin().await?;
        let named = named_in_jobs(&mut transaction, project).await?;
        // Every other table hangs on this one, and goes with it.
        let done = sqlx::query("DELETE FROM projects WHERE id = $1 AND obliterating")
            .bind(project)
            .execute(&mut *transaction)
            .await?;
        if done.rows_affected() == 1 {
            queue::remove_waiting(&mut transaction, &named).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// How many rows of the project are left, in every table that can hold one.
    pub async fn count_rows(&self, project: ProjectId) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "WITH c AS (SELECT id FROM campaigns WHERE project_id = $1),
                  r AS (SELECT id FROM runs WHERE campaign_id IN (SELECT id FROM c)),
                  f AS (SELECT id FROM files WHERE run_id IN (SELECT id FROM r))
             SELECT (SELECT count(*) FROM projects WHERE id = $1)
                 + (SELECT count(*) FROM project_roles WHERE project_id = $1)
                 + (SELECT count(*) FROM script_answers WHERE project_id = $1)
                 + (SELECT count(*) FROM c) + (SELECT count(*) FROM r) + (SELECT count(*) FROM f)
                 + (SELECT count(*) FROM boards WHERE campaign_id IN (SELECT id FROM c))
                 + (SELECT count(*) FROM board_records WHERE campaign_id IN (SELECT id FROM c))
                 + (SELECT count(*) FROM messages WHERE campaign_id IN (SELECT id FROM c))
                 + (SELECT count(*) FROM incident_cards WHERE campaign_id IN (SELECT id FROM c))
                 + (SELECT count(*) FROM reports WHERE campaign_id IN (SELECT id FROM c))
                 + (SELECT count(*) FROM file_parts WHERE file_id IN (SELECT id FROM f))
                 + (SELECT count(*) FROM script_results WHERE run_id IN (SELECT id FROM r))
                 + (SELECT count(*) FROM label_choices WHERE run_id IN (SELECT id FROM r))
                 + (SELECT count(*) FROM dependency_answers WHERE run_id IN (SELECT id FROM r))
                 + (SELECT count(*) FROM analyses WHERE run_id IN (SELECT id FROM r))
                 + (SELECT count(*) FROM phase_edges WHERE run_id IN (SELECT id FROM r))",
        )
        .bind(Uuid::from_u128(project.0))
        .fetch_one(&self.pool)
        .await?)
    }

    /// Only the line that stays is left.
    pub async fn finish_obliteration(&self, project: ProjectId) -> Result<()> {
        sqlx::query(
            "UPDATE obliterations SET done_at = now(), failed = false,
                 files_left = NULL, rows_left = NULL
             WHERE project_id = $1 AND done_at IS NULL",
        )
        .bind(Uuid::from_u128(project.0))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Notes that something is left, and tries again after `wait`.
    pub async fn fail_obliteration(
        &self,
        project: ProjectId,
        left: Option<Left>,
        wait: SignedDuration,
    ) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "UPDATE obliterations SET failed = true, files_left = $2, rows_left = $3
             WHERE project_id = $1 AND done_at IS NULL",
        )
        .bind(Uuid::from_u128(project.0))
        .bind(left.map(|left| left.files))
        .bind(left.map(|left| left.rows))
        .execute(&mut *transaction)
        .await?;
        queue::add_obliteration(&mut transaction, project, wait).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Hands it back because this worker stops. The start doesn't count.
    pub async fn hand_back_obliteration(&self, project: ProjectId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query("UPDATE obliterations SET starts = starts - 1 WHERE project_id = $1")
            .bind(Uuid::from_u128(project.0))
            .execute(&mut *transaction)
            .await?;
        queue::add_obliteration(&mut transaction, project, SignedDuration::ZERO).await?;
        transaction.commit().await?;
        Ok(())
    }
}
