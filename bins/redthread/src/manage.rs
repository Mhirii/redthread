//! The commands typed on the server. Their text is for the operator, so it isn't in a text file.

use redthread_service::{MIN_PASSWORD_LENGTH, Operator};
use redthread_storage::Store;

use crate::config::{UserCommand, WorkspaceCommand, secret};
use crate::run::Result;

async fn operator() -> Result<Operator> {
    let store = Store::connect(&secret("DATABASE_URL")?, 2).await?;
    // The first command can come before the first server.
    store.migrate().await?;
    Ok(Operator::new(store))
}

/// Only from standard input: arguments end up in the shell history and the process list.
fn read_password() -> Result<String> {
    eprintln!("Password, at least {MIN_PASSWORD_LENGTH} characters:");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

pub async fn workspace(command: WorkspaceCommand) -> Result<()> {
    match command {
        WorkspaceCommand::Create { name } => {
            operator().await?.create_workspace(&name).await?;
            println!("Workspace created.");
        }
    }
    Ok(())
}

pub async fn user(command: UserCommand) -> Result<()> {
    match command {
        UserCommand::Add { email } => {
            let operator = operator().await?;
            operator.add_user(&email, &read_password()?).await?;
            println!("User added.");
        }
        UserCommand::SetRole {
            email,
            workspace,
            role,
            project,
        } => {
            let operator = operator().await?;
            match project {
                Some(project) => {
                    operator
                        .set_project_role(&email, &workspace, &project, role)
                        .await?;
                }
                None => operator.set_role(&email, &workspace, role).await?,
            }
            println!("Role set.");
        }
        UserCommand::ResetPassword { email } => {
            let operator = operator().await?;
            operator.reset_password(&email, &read_password()?).await?;
            println!("Password changed, and every session revoked.");
        }
    }
    Ok(())
}
