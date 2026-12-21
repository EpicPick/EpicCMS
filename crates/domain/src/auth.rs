//! Roles, scopes and actor kinds.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

/// Fine grained permission. Tokens carry explicit scopes; roles map to scope sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Scope {
    #[serde(rename = "spaces:read")]
    SpacesRead,
    #[serde(rename = "schemas:read")]
    SchemasRead,
    #[serde(rename = "schemas:write")]
    SchemasWrite,
    #[serde(rename = "content:read")]
    ContentRead,
    #[serde(rename = "content:write")]
    ContentWrite,
    #[serde(rename = "content:destructive")]
    ContentDestructive,
    #[serde(rename = "content:publish")]
    ContentPublish,
    #[serde(rename = "assets:read")]
    AssetsRead,
    #[serde(rename = "assets:write")]
    AssetsWrite,
    #[serde(rename = "preview:read")]
    PreviewRead,
    #[serde(rename = "export:read")]
    ExportRead,
    #[serde(rename = "import:write")]
    ImportWrite,
    #[serde(rename = "settings:write")]
    SettingsWrite,
    #[serde(rename = "members:write")]
    MembersWrite,
    #[serde(rename = "audit:read")]
    AuditRead,
    /// Answers to forms: personal data of visitors.
    #[serde(rename = "submissions:read")]
    SubmissionsRead,
}

impl Scope {
    pub const CUSTOM: [(Scope, &'static str); 10] = [
        (Self::ContentRead, "Lire les contenus"),
        (Self::ContentWrite, "Modifier les brouillons"),
        (
            Self::ContentDestructive,
            "Supprimer des contenus et des blocs",
        ),
        (Self::ContentPublish, "Valider et publier"),
        (Self::PreviewRead, "Ouvrir les aperçus"),
        (Self::AssetsRead, "Lire les médias"),
        (Self::AssetsWrite, "Gérer les médias"),
        (Self::SchemasWrite, "Modifier les composants"),
        (Self::AuditRead, "Lire le journal"),
        (Self::SubmissionsRead, "Lire les réponses aux formulaires"),
    ];

    pub fn custom(scopes: &[Scope]) -> Result<BTreeSet<Scope>, &'static str> {
        use Scope::*;
        let mut set = BTreeSet::from([SpacesRead, SchemasRead]);
        for &s in scopes {
            if !Self::CUSTOM.iter().any(|(allowed, _)| *allowed == s)
                && !matches!(s, SpacesRead | SchemasRead)
            {
                return Err("Permission réservée aux rôles intégrés.");
            }
            set.insert(s);
        }
        for (permission, required) in [
            (ContentWrite, ContentRead),
            (ContentDestructive, ContentWrite),
            (ContentPublish, ContentWrite),
            (PreviewRead, ContentRead),
            (AssetsWrite, AssetsRead),
            (SchemasWrite, ContentRead),
        ] {
            if set.contains(&permission) && !set.contains(&required) {
                return Err(
                    "Activez la lecture avant l’écriture et la modification avant la publication ou la suppression.",
                );
            }
        }
        Ok(set)
    }
    pub const ALL: [Scope; 16] = [
        Scope::SpacesRead,
        Scope::SchemasRead,
        Scope::SchemasWrite,
        Scope::ContentRead,
        Scope::ContentWrite,
        Scope::ContentDestructive,
        Scope::ContentPublish,
        Scope::AssetsRead,
        Scope::AssetsWrite,
        Scope::PreviewRead,
        Scope::ExportRead,
        Scope::ImportWrite,
        Scope::SettingsWrite,
        Scope::MembersWrite,
        Scope::AuditRead,
        Scope::SubmissionsRead,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Scope::SpacesRead => "spaces:read",
            Scope::SchemasRead => "schemas:read",
            Scope::SchemasWrite => "schemas:write",
            Scope::ContentRead => "content:read",
            Scope::ContentWrite => "content:write",
            Scope::ContentDestructive => "content:destructive",
            Scope::ContentPublish => "content:publish",
            Scope::AssetsRead => "assets:read",
            Scope::AssetsWrite => "assets:write",
            Scope::PreviewRead => "preview:read",
            Scope::ExportRead => "export:read",
            Scope::ImportWrite => "import:write",
            Scope::SettingsWrite => "settings:write",
            Scope::MembersWrite => "members:write",
            Scope::AuditRead => "audit:read",
            Scope::SubmissionsRead => "submissions:read",
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Scope {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Scope::ALL
            .iter()
            .copied()
            .find(|sc| sc.as_str() == s)
            .ok_or_else(|| format!("unknown scope `{s}`"))
    }
}

/// Space membership role (RBAC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Admin,
    Developer,
    Publisher,
    Editor,
    Viewer,
}

impl Role {
    pub const ALL: [Role; 6] = [
        Role::Owner,
        Role::Admin,
        Role::Developer,
        Role::Publisher,
        Role::Editor,
        Role::Viewer,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Admin => "admin",
            Role::Developer => "developer",
            Role::Publisher => "publisher",
            Role::Editor => "editor",
            Role::Viewer => "viewer",
        }
    }

    /// Scopes granted by the role. An editor never receives `content:publish`.
    pub fn scopes(self) -> BTreeSet<Scope> {
        use Scope::*;
        let read = [SpacesRead, SchemasRead, ContentRead, AssetsRead];
        let mut set: BTreeSet<Scope> = read.into_iter().collect();
        match self {
            Role::Owner | Role::Admin => set.extend(Scope::ALL),
            Role::Developer => set.extend([
                SchemasWrite,
                ContentWrite,
                ContentDestructive,
                AssetsWrite,
                SettingsWrite,
                ExportRead,
                ImportWrite,
                PreviewRead,
                AuditRead,
            ]),
            Role::Publisher => set.extend([
                ContentWrite,
                ContentDestructive,
                ContentPublish,
                AssetsWrite,
                PreviewRead,
                AuditRead,
                SubmissionsRead,
            ]),
            Role::Editor => set.extend([
                ContentWrite,
                ContentDestructive,
                AssetsWrite,
                PreviewRead,
                SubmissionsRead,
            ]),
            Role::Viewer => {}
        }
        set
    }

    pub fn allows(self, scope: Scope) -> bool {
        self.scopes().contains(&scope)
    }
}

impl FromStr for Role {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Role::ALL
            .iter()
            .copied()
            .find(|r| r.as_str() == s)
            .ok_or_else(|| format!("unknown role `{s}`"))
    }
}

/// Who performed an action. Stored in audit events and revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    User,
    Api,
    Mcp,
    System,
}

impl ActorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ActorKind::User => "user",
            ActorKind::Api => "api",
            ActorKind::Mcp => "mcp",
            ActorKind::System => "system",
        }
    }
}

/// Kind of API credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    Delivery,
    Management,
    Mcp,
}

impl TokenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TokenKind::Delivery => "delivery",
            TokenKind::Management => "management",
            TokenKind::Mcp => "mcp",
        }
    }
    pub fn prefix(self) -> &'static str {
        match self {
            TokenKind::Delivery => "ecms_dlv_",
            TokenKind::Management => "ecms_mgt_",
            TokenKind::Mcp => "ecms_mcp_",
        }
    }
}

impl FromStr for TokenKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "delivery" => Ok(TokenKind::Delivery),
            "management" => Ok(TokenKind::Management),
            "mcp" => Ok(TokenKind::Mcp),
            _ => Err(format!("unknown token kind `{s}`")),
        }
    }
}

/// Space policy for publication by automated agents (MCP).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentPublishPolicy {
    Forbidden,
    ApprovalRequired,
    Allowed,
}

impl AgentPublishPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentPublishPolicy::Forbidden => "forbidden",
            AgentPublishPolicy::ApprovalRequired => "approval_required",
            AgentPublishPolicy::Allowed => "allowed",
        }
    }
}

impl FromStr for AgentPublishPolicy {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "forbidden" => Ok(Self::Forbidden),
            "approval_required" => Ok(Self::ApprovalRequired),
            "allowed" => Ok(Self::Allowed),
            _ => Err(format!("unknown agent publish policy `{s}`")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_cannot_publish() {
        assert!(!Role::Editor.allows(Scope::ContentPublish));
        assert!(Role::Editor.allows(Scope::ContentWrite));
        assert!(Role::Publisher.allows(Scope::ContentPublish));
        assert!(!Role::Developer.allows(Scope::ContentPublish));
        assert!(!Role::Viewer.allows(Scope::ContentWrite));
        assert!(Role::Owner.allows(Scope::MembersWrite));
    }

    #[test]
    fn custom_permissions_are_explicit() {
        use Scope::*;
        assert!(Scope::custom(&[ContentRead, ContentPublish]).is_err());
        assert!(Scope::custom(&[MembersWrite]).is_err());
        assert!(
            !Scope::custom(&[ContentRead, ContentWrite])
                .unwrap()
                .contains(&ContentDestructive)
        );
    }

    #[test]
    fn scope_roundtrip() {
        for s in Scope::ALL {
            assert_eq!(s.as_str().parse::<Scope>().unwrap(), s);
            let json = serde_json::to_string(&s).unwrap();
            assert_eq!(json, format!("\"{}\"", s.as_str()));
        }
        assert!("content:delete".parse::<Scope>().is_err());
    }
}
