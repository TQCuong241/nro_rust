use crate::ServiceError;
use nro_domain::PlayerSnapshot;
use nro_persistence::{AccountRecord, AccountRepository, NewPlayer, PlayerRepository};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoginOutcome {
    InvalidCredentials,
    PasswordMismatch,
    AccountNotFound,
    Banned,
    NeedsCharacter(AccountRecord),
    Ready {
        account: AccountRecord,
        player: Box<PlayerSnapshot>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CreatePlayerOutcome {
    Created(Box<PlayerSnapshot>),
    AccountAlreadyHasPlayer,
}

#[derive(Debug)]
pub struct AuthService<A, P> {
    accounts: Arc<A>,
    players: Arc<P>,
}

impl<A, P> AuthService<A, P>
where
    A: AccountRepository,
    P: PlayerRepository,
{
    #[must_use]
    pub fn new(accounts: Arc<A>, players: Arc<P>) -> Self {
        Self { accounts, players }
    }

    pub fn login(&self, username: &str, password: &str) -> Result<LoginOutcome, ServiceError> {
        match self.login_detailed(username, password)? {
            LoginOutcome::PasswordMismatch | LoginOutcome::AccountNotFound => {
                Ok(LoginOutcome::InvalidCredentials)
            }
            other => Ok(other),
        }
    }

    pub fn login_detailed(
        &self,
        username: &str,
        password: &str,
    ) -> Result<LoginOutcome, ServiceError> {
        match self.accounts.authenticate_detailed(username, password)? {
            nro_persistence::AuthOutcome::AccountNotFound => Ok(LoginOutcome::AccountNotFound),
            nro_persistence::AuthOutcome::PasswordMismatch => Ok(LoginOutcome::PasswordMismatch),
            nro_persistence::AuthOutcome::Success(account) => {
                if account.banned {
                    return Ok(LoginOutcome::Banned);
                }
                match self.players.load_by_account(account.id)? {
                    Some(player) => Ok(LoginOutcome::Ready {
                        account,
                        player: Box::new(player),
                    }),
                    None => Ok(LoginOutcome::NeedsCharacter(account)),
                }
            }
        }
    }

    pub fn create_character(
        &self,
        player: &NewPlayer,
    ) -> Result<CreatePlayerOutcome, ServiceError> {
        if self.players.load_by_account(player.account_id)?.is_some() {
            return Ok(CreatePlayerOutcome::AccountAlreadyHasPlayer);
        }
        self.players.create(player)?;
        let created =
            self.players
                .load_by_account(player.account_id)?
                .ok_or(ServiceError::InvalidState(
                    "created player could not be loaded",
                ))?;
        Ok(CreatePlayerOutcome::Created(Box::new(created)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, Gender};
    use nro_persistence::{MemoryAccountRepository, MemoryPlayerRepository};

    fn service() -> AuthService<MemoryAccountRepository, MemoryPlayerRepository> {
        let accounts = Arc::new(MemoryAccountRepository::new());
        accounts.insert(
            AccountRecord {
                id: AccountId(7),
                username: "tester".to_owned(),
                banned: false,
                active: true,
                is_admin: false,
                vip_level: 0,
            },
            "secret".to_owned(),
        );
        AuthService::new(accounts, Arc::new(MemoryPlayerRepository::new()))
    }

    #[test]
    fn login_then_create_character_flow() {
        let service = service();
        assert!(matches!(
            service.login("tester", "secret").unwrap(),
            LoginOutcome::NeedsCharacter(_)
        ));
        let player = NewPlayer {
            account_id: AccountId(7),
            name: "broly".to_owned(),
            gender: Gender::Saiyan,
            head: 6,
        };
        assert!(matches!(
            service.create_character(&player).unwrap(),
            CreatePlayerOutcome::Created(_)
        ));
        assert!(matches!(
            service.login("tester", "secret").unwrap(),
            LoginOutcome::Ready { .. }
        ));
    }

    #[test]
    fn invalid_password_does_not_reveal_account() {
        let service = service();
        assert_eq!(
            service.login("tester", "wrong").unwrap(),
            LoginOutcome::InvalidCredentials
        );
    }
}
