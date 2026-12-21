//! Authenticated principals and per-space authorization.
use crate::App;
use crate::error::{AppError, AppResult};
use epiccms_domain::auth::{ActorKind, Role, Scope, TokenKind};
use epiccms_persistence::spaces::SpaceRow;
use std::collections::BTreeSet;
use uuid::Uuid;

/// Credential-bound grant (API or MCP token).
#[derive(Debug, Clone)]
pub struct TokenGrant {
    pub token_id: Uuid,
    pub space_id: Uuid,
    pub kind: TokenKind,
    pub scopes: BTreeSet<Scope>,
    pub created_by: Option<Uuid>,
}

/// Who is calling. Built by the adapters (session cookie, bearer token, MCP token).
#[derive(Debug, Clone)]
pub struct Actor {
    pub kind: ActorKind,
    /// User id for humans, token id for API/MCP tokens.
    pub id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub label: String,
    pub is_instance_admin: bool,
    pub token: Option<TokenGrant>,
    pub request_id: Option<String>,
}

impl Actor {
    pub fn system(label: &str) -> Self {
        Actor {
            kind: ActorKind::System,
            id: None,
            user_id: None,
            label: label.into(),
            is_instance_admin: true,
            token: None,
            request_id: None,
        }
    }

    pub fn with_request_id(mut self, id: Option<String>) -> Self {
        self.request_id = id;
        self
    }

    /// Stable key used for idempotency records.
    pub fn key(&self) -> String {
        format!(
            "{}:{}",
            self.kind.as_str(),
            self.id.map(|i| i.to_string()).unwrap_or_default()
        )
    }

    pub fn is_agent(&self) -> bool {
        self.kind == ActorKind::Mcp
    }
}

/// Resolved space + effective scopes of the actor in it.
#[derive(Debug, Clone)]
pub struct SpaceAccess {
    pub custom_role: Option<String>,
    pub space: SpaceRow,
    pub role: Option<Role>,
    pub scopes: BTreeSet<Scope>,
}

impl SpaceAccess {
    pub fn id(&self) -> Uuid {
        self.space.id
    }

    pub fn can(&self, scope: Scope) -> bool {
        self.scopes.contains(&scope)
    }

    pub fn require(&self, scope: Scope) -> AppResult<()> {
        if self.can(scope) {
            Ok(())
        } else {
            Err(AppError::forbidden(format!("missing permission `{scope}`")))
        }
    }

    pub fn scope_strings(&self) -> Vec<String> {
        self.scopes.iter().map(|s| s.as_str().to_string()).collect()
    }
}

impl App {
    /// Resolves `space_ref` (slug or UUID) and computes the actor's scopes. Spaces the actor
    /// cannot access are reported as *not found* to avoid leaking their existence.
    pub async fn access(&self, actor: &Actor, space_ref: &str) -> AppResult<SpaceAccess> {
        let space = self
            .resolve_space(space_ref)
            .await?
            .ok_or_else(|| AppError::not_found("space"))?;
        self.access_to(actor, space).await
    }

    pub async fn access_to(&self, actor: &Actor, space: SpaceRow) -> AppResult<SpaceAccess> {
        let access = self.authorize_space(actor, space).await?;
        epiccms_persistence::select_space(access.id());
        Ok(access)
    }

    async fn authorize_space(&self, actor: &Actor, space: SpaceRow) -> AppResult<SpaceAccess> {
        if let Some(grant) = &actor.token {
            if grant.space_id != space.id {
                return Err(AppError::not_found("space"));
            }
            return Ok(SpaceAccess {
                custom_role: None,
                space,
                role: None,
                scopes: grant.scopes.clone(),
            });
        }
        if actor.kind == ActorKind::System {
            return Ok(SpaceAccess {
                custom_role: None,
                space,
                role: Some(Role::Owner),
                scopes: Scope::ALL.into_iter().collect(),
            });
        }
        let user_id = actor
            .user_id
            .ok_or_else(|| AppError::Unauthorized("no user".into()))?;
        match epiccms_persistence::spaces::grants(&self.db, space.id, user_id).await? {
            Some((name, Some(raw))) => {
                let raw = raw
                    .iter()
                    .map(|s| s.parse())
                    .collect::<Result<Vec<Scope>, _>>()
                    .map_err(AppError::Internal)?;
                let scopes = Scope::custom(&raw).map_err(AppError::forbidden)?;
                let role = if scopes.contains(&Scope::ContentPublish) {
                    Role::Publisher
                } else if scopes.contains(&Scope::ContentWrite) {
                    Role::Editor
                } else {
                    Role::Viewer
                };
                Ok(SpaceAccess {
                    custom_role: Some(name),
                    space,
                    role: Some(role),
                    scopes,
                })
            }
            Some((name, None)) => {
                let role = name.parse::<Role>().map_err(AppError::Internal)?;
                Ok(SpaceAccess {
                    custom_role: None,
                    space,
                    role: Some(role),
                    scopes: role.scopes(),
                })
            }
            None if actor.is_instance_admin => Ok(SpaceAccess {
                custom_role: None,
                space,
                role: Some(Role::Owner),
                scopes: Role::Owner.scopes(),
            }),
            None => Err(AppError::not_found("space")),
        }
    }

    pub async fn resolve_space(&self, space_ref: &str) -> AppResult<Option<SpaceRow>> {
        if let Ok(id) = Uuid::parse_str(space_ref) {
            return Ok(epiccms_persistence::spaces::find_space(&self.db, id).await?);
        }
        Ok(epiccms_persistence::spaces::find_space_by_slug(&self.db, space_ref).await?)
    }
}
