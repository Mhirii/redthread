use std::sync::{Arc, OnceLock};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::{Result, ServiceError};

pub const MIN_PASSWORD_LENGTH: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a password needs at least {MIN_PASSWORD_LENGTH} characters")]
pub struct WeakPassword;

pub(crate) fn check_strength(password: &str) -> Result<(), WeakPassword> {
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Err(WeakPassword);
    }
    Ok(())
}

/// Argon2id, off the async threads. Each hash takes about 19 MB, so only a few run at once.
#[derive(Clone)]
pub(crate) struct Hasher {
    slots: Arc<Semaphore>,
    /// Checked when the email is unknown, so that takes as long as a wrong password.
    decoy: Arc<OnceLock<Option<String>>>,
}

impl Default for Hasher {
    fn default() -> Self {
        let slots = std::thread::available_parallelism().map_or(2, usize::from);
        Self {
            slots: Arc::new(Semaphore::new(slots)),
            decoy: Arc::default(),
        }
    }
}

fn hash(password: &str) -> Option<String> {
    let hash = Argon2::default().hash_password(password.as_bytes()).ok()?;
    Some(hash.to_string())
}

fn matches(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|stored| {
        Argon2::default()
            .verify_password(password.as_bytes(), &stored)
            .is_ok()
    })
}

impl Hasher {
    async fn run<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
        let slot = Arc::clone(&self.slots)
            .acquire_owned()
            .await
            .map_err(|_| ServiceError::Internal("the password hasher is closed"))?;
        // The slot goes with the work: a request that gives up doesn't stop its hash.
        tokio::task::spawn_blocking(move || {
            let result = work();
            drop(slot);
            result
        })
        .await
        .map_err(|_| ServiceError::Internal("hashing a password failed"))
    }

    pub async fn hash(&self, password: &str) -> Result<String> {
        let password = password.to_owned();
        self.run(move || hash(&password))
            .await?
            .ok_or(ServiceError::Internal("hashing a password failed"))
    }

    /// `None` is an unknown email: it never matches, and takes as long.
    pub async fn matches(&self, password: &str, stored: Option<String>) -> Result<bool> {
        let password = password.to_owned();
        let decoy = Arc::clone(&self.decoy);
        self.run(move || match stored {
            Some(stored) => matches(&password, &stored),
            None => {
                if let Some(decoy) = decoy.get_or_init(|| hash("nobody has this password")) {
                    matches(&password, decoy);
                }
                false
            }
        })
        .await
    }

    /// Prepares the decoy, so the first unknown email isn't slower than the others.
    pub async fn warm_up(&self) -> Result<()> {
        self.matches("", None).await.map(drop)
    }
}
