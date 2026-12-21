//! Data transfer objects of the EpicCMS APIs (`/api/v1`, `/delivery/v1`, `/preview/v1`, MCP)
//! and messages of the preview protocol (`epiccms.preview` v1).
//!
//! DTOs are distinct from database rows and from domain types; JSON uses camelCase.
//! This crate compiles to `wasm32-unknown-unknown` for the admin UI.
#![forbid(unsafe_code)]

pub mod explorer;
pub mod preview;

pub use epiccms_domain::compatibility::SiteBlocks;
pub use epiccms_domain::diff::DocumentDiff;
pub use epiccms_domain::document::FocusPoint;
pub use epiccms_domain::library::Organization;
pub use epiccms_domain::ops::{NewBlock, Operation};
pub use epiccms_domain::schema::{
    ComponentKind, ComponentSchema, FieldDef, FieldKind, SchemaChange,
};
pub use epiccms_domain::workflow::{Step as WorkflowStep, Workflow};
pub use epiccms_domain::{Document, Seo, ValidationIssue};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionRequest {
    pub locale: String,
    pub expected_version: i32,
    pub workflow_version: i32,
    pub from: String,
    pub to: String,
}

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use time::OffsetDateTime;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscussionRequest {
    pub locale: String,
    pub expected_version: i32,
    pub kind: String,
    #[serde(default)]
    pub message: String,
    pub recipient_id: Option<Uuid>,
    pub expected_event: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscussionEvent {
    pub id: Uuid,
    pub item_id: Uuid,
    pub path: String,
    pub locale: String,
    pub revision: i32,
    pub author: String,
    pub kind: String,
    pub message: String,
    pub recipient: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Discussion {
    pub members: Vec<(Uuid, String)>,
    pub events: Vec<DiscussionEvent>,
    pub assignee: Option<String>,
    pub correction_pending: bool,
}
use uuid::Uuid;

/// Cursor-paginated list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub data: Vec<T>,
    pub next_cursor: Option<String>,
}

/// RFC 9457 Problem Details body returned on errors.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<ValidationIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i32>,
}

// ---------------------------------------------------------------- auth & users

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub is_instance_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub user: UserDto,
    pub csrf_token: String,
    pub spaces: Vec<SpaceDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateUserRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
    #[serde(default)]
    pub is_instance_admin: bool,
}

// ---------------------------------------------------------------- spaces

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OrganizationDto {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpaceDto {
    #[serde(default)]
    pub site_blocks: Option<SiteBlocks>,
    pub id: Uuid,
    pub organization_id: Uuid,
    pub slug: String,
    pub name: String,
    pub locales: Vec<String>,
    pub default_locale: String,
    pub locale_fallbacks: BTreeMap<String, String>,
    pub preview_url: Option<String>,
    pub preview_origins: Vec<String>,
    pub agent_publish_policy: String,
    pub guidelines: String,
    /// Role of the current user (absent for tokens).
    pub role: Option<String>,
    /// Effective scopes of the caller in this space.
    pub scopes: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// The space can be duplicated to start a new project.
    #[serde(default)]
    pub is_template: bool,
}

/// Read-only examples from the bundled kit, available before a space exists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectTemplate {
    pub key: String,
    pub name: String,
    pub pages: Vec<PageSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageSample {
    pub key: String,
    pub name: String,
    pub fields: serde_json::Value,
}

/// Starts a new space from an existing one (instance administrators).
/// Copies components, page templates, settings and optionally contents and media;
/// never members, tokens, webhooks or publication state.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSpaceRequest {
    pub name: String,
    #[serde(default)]
    pub slug: Option<String>,
    /// Copy draft contents and their media too (default: structure only).
    #[serde(default)]
    pub include_contents: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSpaceResult {
    pub space: SpaceDto,
    pub components: usize,
    pub templates: usize,
    #[serde(default)]
    pub saved_blocks: usize,
    pub contents: usize,
    pub assets: usize,
}

/// A pre-filled document to start a content from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemplateDto {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub content_type: String,
    /// Names of the top-level sections, in order (for previews).
    pub sections: Vec<String>,
    pub document: Document,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// How a saved block behaves once placed in a page.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SavedMode {
    /// Independent copy, content included.
    #[default]
    Copy,
    /// Structure and settings only, filled in on each page.
    Layout,
    /// One source shown on every page that uses it.
    Synced,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedBlockDto {
    /// For a synchronised block, the id of its `shared_block` content.
    pub id: Uuid,
    pub name: String,
    pub mode: SavedMode,
    pub blocks: Vec<Value>,
    /// Synchronised blocks: language of `blocks`.
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub published: bool,
    /// The draft is ahead of the published version.
    #[serde(default)]
    pub changed: bool,
    /// Number of pages showing a synchronised block.
    #[serde(default)]
    pub pages: usize,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateSavedBlockRequest {
    pub name: String,
    #[serde(default)]
    pub mode: SavedMode,
    pub blocks: Vec<Value>,
    /// Language of a synchronised block (default: the space's).
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedBlockUsage {
    pub content_id: Uuid,
    pub name: String,
    pub locale: String,
    pub path: String,
    pub published: bool,
}

/// Saves a template from an existing content (`from`) or from a document.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateTemplateRequest {
    pub name: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub from: Option<TemplateSource>,
    #[serde(default)]
    pub document: Option<Document>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSource {
    pub content_id: Uuid,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateSpaceRequest {
    /// Organization slug; created if it does not exist (instance admins only).
    pub organization: String,
    pub name: String,
    #[serde(default)]
    pub slug: Option<String>,
    pub locales: Vec<String>,
    #[serde(default)]
    pub default_locale: Option<String>,
    #[serde(default)]
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSpaceRequest {
    #[serde(
        default,
        with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub site_blocks: Option<Option<SiteBlocks>>,
    pub name: Option<String>,
    pub locales: Option<Vec<String>>,
    pub default_locale: Option<String>,
    pub locale_fallbacks: Option<BTreeMap<String, String>>,
    /// `Some(None)` clears the preview URL.
    #[serde(
        default,
        with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub preview_url: Option<Option<String>>,
    pub preview_origins: Option<Vec<String>>,
    pub agent_publish_policy: Option<String>,
    pub guidelines: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemberDto {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertMemberRequest {
    pub email: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub kind: String,
    pub id: Uuid,
    pub title: String,
    pub detail: String,
    pub locale: Option<String>,
    pub block_id: Option<Uuid>,
    pub campaign_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomRoleDto {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    pub scopes: Vec<epiccms_domain::auth::Scope>,
    #[serde(default)]
    pub version: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenDto {
    pub id: Uuid,
    pub kind: String,
    pub name: String,
    pub prefix: String,
    pub scopes: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTokenRequest {
    #[serde(default)]
    pub oauth: Option<OAuthBinding>,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_in_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthBinding {
    pub client_id: String,
    pub subject: String,
}

/// The secret is shown once and never stored in clear.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreatedToken {
    pub token: TokenDto,
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RedirectDto {
    pub id: Uuid,
    pub from: String,
    pub to: String,
    pub status: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRedirectRequest {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub status: Option<i32>,
}

// ---------------------------------------------------------------- components

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentDto {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub kind: String,
    pub latest_version: i32,
    pub schema: ComponentSchema,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// Folder of the component library (e.g. "En-têtes"); none = unsorted.
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentVersionDto {
    pub version: i32,
    pub schema: ComponentSchema,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateComponentRequest {
    pub schema: ComponentSchema,
    /// Folder, icon and tags (optional).
    #[serde(default, flatten)]
    pub organization: Organization,
}

/// Moves a component to a folder and sets its icon and tags (no new schema version).
pub type OrganizeComponentRequest = Organization;

/// A ready-made set of components that can be installed into a space.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KitDto {
    pub key: String,
    pub name: String,
    pub description: String,
    pub components: usize,
    #[serde(default)]
    pub templates: usize,
    /// Components of the kit whose key already exists in the space.
    pub installed: usize,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KitInstallResult {
    pub created: Vec<String>,
    pub skipped: Vec<String>,
    /// Content types whose sections field now accepts the new blocks.
    pub extended: Vec<String>,
    /// Page templates added.
    #[serde(default)]
    pub templates: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVersionRequest {
    pub schema: ComponentSchema,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewVersionResult {
    pub dry_run: bool,
    /// Created version (absent on dry-run or when nothing changed).
    pub version: Option<i32>,
    pub compatible: bool,
    pub changes: Vec<SchemaChange>,
    /// Contents currently using this component (any version).
    pub affected_contents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateComponentRequest {
    pub from_version: i32,
    pub to_version: i32,
    #[serde(default)]
    pub dry_run: bool,
    /// Allow incompatible changes (values of removed/changed fields are dropped).
    #[serde(default)]
    pub accept_data_loss: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationReport {
    pub dry_run: bool,
    pub from_version: i32,
    pub to_version: i32,
    pub changes: Vec<SchemaChange>,
    pub migrated: Vec<MigratedContent>,
    pub skipped: Vec<MigratedContent>,
    pub failed: Vec<MigratedContent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MigratedContent {
    pub content_id: Uuid,
    pub locale: String,
    pub blocks: usize,
    pub new_revision: Option<i32>,
    pub message: Option<String>,
}

// ---------------------------------------------------------------- folders

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub slug: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFolderRequest {
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub slug: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFolderRequest {
    pub name: Option<String>,
    #[serde(default, with = "double_option")]
    pub parent_id: Option<Option<Uuid>>,
}

// ---------------------------------------------------------------- contents

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContentSummaryDto {
    #[serde(default)]
    pub block_versions: SiteBlocks,
    pub id: Uuid,
    pub name: String,
    #[serde(rename = "type")]
    pub content_type: String,
    pub locale: String,
    pub path: String,
    pub folder_id: Option<Uuid>,
    pub version: i32,
    /// draft | published | changed | archived
    pub state: String,
    pub workflow_state: String,
    pub published_version: Option<i32>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub last_author: String,
    pub last_author_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocaleStatus {
    pub locale: String,
    pub path: String,
    pub version: i32,
    pub published_version: Option<i32>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContentDto {
    pub id: Uuid,
    pub space_id: Uuid,
    pub name: String,
    #[serde(rename = "type")]
    pub content_type: String,
    pub folder_id: Option<Uuid>,
    pub external_id: Option<String>,
    pub locale: String,
    pub path: String,
    /// Draft revision number, used as the optimistic-concurrency version.
    pub version: i32,
    pub revision_id: Uuid,
    pub content_hash: String,
    pub document: Document,
    pub state: String,
    pub workflow_state: String,
    pub published_version: Option<i32>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    pub locales: Vec<LocaleStatus>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateContentRequest {
    #[serde(rename = "type")]
    pub content_type: String,
    pub name: String,
    #[serde(default)]
    pub locale: Option<String>,
    /// Full path ("/services"); derived from folder + name when absent.
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub folder_id: Option<Uuid>,
    /// Initial root fields (validated).
    #[serde(default)]
    pub fields: Option<serde_json::Map<String, Value>>,
    #[serde(default)]
    pub seo: Option<Seo>,
    #[serde(default)]
    pub external_id: Option<String>,
    /// Start from a page template (key or id); `fields` override the template's.
    #[serde(default)]
    pub template: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateContentRequest {
    pub name: Option<String>,
    #[serde(default, with = "double_option")]
    pub folder_id: Option<Option<Uuid>>,
    pub locale: Option<String>,
    pub path: Option<String>,
    /// draft | ready
    pub workflow_state: Option<String>,
    pub archived: Option<bool>,
}

/// Saves a new draft revision, either from a full document or from structured operations.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SaveRevisionRequest {
    #[serde(default)]
    pub locale: Option<String>,
    /// Expected current version (may also be given with `If-Match`).
    #[serde(default)]
    pub expected_version: Option<i32>,
    #[serde(default)]
    pub document: Option<Document>,
    #[serde(default)]
    pub operations: Vec<Operation>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaveRevisionResult {
    pub dry_run: bool,
    pub content_id: Uuid,
    pub locale: String,
    /// New revision number (= new version); unchanged on dry-run or no-op.
    pub version: i32,
    pub revision_id: Option<Uuid>,
    pub content_hash: String,
    pub changed: bool,
    pub summary: String,
    pub diff: DocumentDiff,
    pub warnings: Vec<String>,
    pub created_blocks: Vec<Uuid>,
    pub document: Document,
}

/// Availability of the editor assistant for the current space and caller.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantStatusDto {
    /// `false` when no provider is configured (default) or the caller cannot use it.
    pub enabled: bool,
    /// Provider name (`simulated`, …); absent when disabled.
    pub provider: Option<String>,
    pub max_instruction_chars: usize,
    /// `true` when the conversational assistant (Epic) is available.
    #[serde(default)]
    pub chat: bool,
    /// `true` once the space agreed to send its content to the configured model.
    #[serde(default)]
    pub consent: bool,
    /// `true` when the caller may give or withdraw that agreement (`settings:write`).
    #[serde(default)]
    pub can_consent: bool,
}

/// Asks the assistant to rewrite the plain-text fields of one block (or of the root).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantRewriteRequest {
    #[serde(default)]
    pub locale: Option<String>,
    /// Block to rewrite; absent targets the root fields.
    #[serde(default)]
    pub block_id: Option<Uuid>,
    pub instruction: String,
    /// Draft version the proposal is based on (may also be given with `If-Match`).
    #[serde(default)]
    pub expected_version: Option<i32>,
}

/// Request for a structure-preserving translation proposal (F2).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantTranslateRequest {
    /// Defaults to the default locale of the space.
    #[serde(default)]
    pub source_locale: Option<String>,
    pub target_locale: String,
    /// Optional hint (glossary, tone).
    #[serde(default)]
    pub instruction: Option<String>,
    /// Version of the existing target draft (may also be given with `If-Match`).
    #[serde(default)]
    pub expected_version: Option<i32>,
}

/// Request for an SEO title and meta description suggestion (F4).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantSeoRequest {
    #[serde(default)]
    pub locale: Option<String>,
    /// Optional hint (audience, keyword); the page text is always the source.
    #[serde(default)]
    pub instruction: Option<String>,
    /// Draft version the proposal is based on (may also be given with `If-Match`).
    #[serde(default)]
    pub expected_version: Option<i32>,
}

/// One message of a conversation with Epic. The client keeps the history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantChatMessage {
    /// `user` or `assistant`.
    pub role: String,
    pub content: String,
}

/// Where the user is in the admin (helps Epic understand "this page").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantChatContext {
    #[serde(default)]
    pub content_id: Option<Uuid>,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub block_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantChatRequest {
    #[serde(default)]
    pub previous_site: Option<Uuid>,
    pub messages: Vec<AssistantChatMessage>,
    #[serde(default)]
    pub context: AssistantChatContext,
    /// Live stream opened by the admin (`GET …/assistant/streams/{id}`) to follow Epic.
    #[serde(default)]
    pub stream: Option<Uuid>,
}

/// One action of a plan, described for the person who validates it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantPlanAction {
    /// `create_page`, `update_content`, `create_translation` or `create_component`.
    pub kind: String,
    pub title: String,
    pub details: Vec<String>,
    pub content_id: Option<Uuid>,
    pub locale: Option<String>,
    pub destructive: bool,
}

/// Actions staged by Epic. Nothing is written until the plan is applied.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantPlanDto {
    #[serde(default)]
    pub site: Option<SitePreview>,
    /// Pages created or changed by a page plan, as they will look once applied.
    #[serde(default)]
    pub preview: Option<SitePreview>,
    pub id: Uuid,
    pub actions: Vec<AssistantPlanAction>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SitePreview {
    pub name: String,
    pub tagline: String,
    pub email: Option<String>,
    pub locale: String,
    pub pages: Vec<PageSample>,
    /// Fields of the proposed `site_theme` global, when the proposal has one.
    #[serde(default)]
    pub theme: Option<serde_json::Value>,
    /// Images shown by the preview: asset id → {url (signed, one hour), alt, width, height}.
    #[serde(default)]
    pub assets: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantChatResponse {
    pub reply: String,
    pub provider: String,
    pub plan: Option<AssistantPlanDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantAppliedAction {
    pub kind: String,
    pub title: String,
    pub content_id: Option<Uuid>,
    pub locale: Option<String>,
    pub version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantApplyFailure {
    pub index: usize,
    pub title: String,
    pub message: String,
}

/// Result of applying a plan: actions run in order and stop at the first failure.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantApplyResult {
    pub applied: Vec<AssistantAppliedAction>,
    pub failed: Option<AssistantApplyFailure>,
}

/// One field changed by a proposal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantFieldChange {
    pub field: String,
    pub label: String,
    pub before: String,
    pub after: String,
}

/// A proposal is never written: accepting it means saving `operations` as a new
/// revision with `expectedVersion = baseVersion` (`POST …/revisions`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantProposalDto {
    /// `proposal` or `refused`.
    pub outcome: String,
    pub provider: String,
    pub content_id: Uuid,
    pub locale: String,
    pub block_id: Option<Uuid>,
    pub base_version: i32,
    /// Reason given by the provider when it refuses.
    pub reason: Option<String>,
    pub changes: Vec<AssistantFieldChange>,
    pub operations: Vec<Operation>,
    pub summary: String,
    pub warnings: Vec<String>,
    /// Translation proposals (F2): source of the texts.
    #[serde(default)]
    pub source_locale: Option<String>,
    /// Source draft version the translation was computed from.
    #[serde(default)]
    pub source_version: Option<i32>,
    /// The target locale does not exist yet: accepting creates it from the source.
    #[serde(default)]
    pub creates_translation: bool,
    /// Texts already translated in the target, left untouched.
    #[serde(default)]
    pub protected: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRequest {
    pub locale: Option<String>,
    pub revision: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub publish_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicationSchedule {
    pub id: Uuid,
    pub locale: String,
    pub revision: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub publish_at: OffsetDateTime,
    pub failure: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CampaignItemDto {
    pub base_revision: Option<i32>,
    pub online_revision: Option<i32>,
    pub conflict: bool,
    pub preserved: bool,
    pub content_id: Uuid,
    pub name: String,
    pub content_type: String,
    pub locale: String,
    pub path: String,
    /// Revision published by the campaign.
    pub revision: i32,
    pub current_revision: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CampaignDto {
    pub id: Uuid,
    pub name: String,
    #[serde(with = "time::serde::rfc3339::option", default)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option", default)]
    pub ends_at: Option<OffsetDateTime>,
    /// draft, scheduled, live, ended or failed.
    pub status: String,
    pub failure: Option<String>,
    pub items: Vec<CampaignItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPublication {
    pub content_id: Uuid,
    pub name: String,
    pub locale: String,
    #[serde(with = "time::serde::rfc3339")]
    pub publish_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FormAnswer {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionDto {
    pub id: Uuid,
    pub content_id: Uuid,
    pub block_id: Uuid,
    pub form: String,
    pub path: String,
    pub locale: String,
    pub answers: Vec<FormAnswer>,
    pub read: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// A form that received answers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormDto {
    pub block_id: Uuid,
    pub content_id: Uuid,
    pub name: String,
    pub path: String,
    pub total: i64,
    pub unread: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentDto {
    pub id: Uuid,
    /// Commented block; absent: the whole page.
    pub block_id: Option<Uuid>,
    pub author: String,
    pub message: String,
    pub revision: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDecision {
    /// approved or changes.
    pub decision: String,
    pub by: String,
    pub revision: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewLinkDto {
    pub id: Uuid,
    pub label: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub expired: bool,
    pub decision: Option<ReviewDecision>,
    pub comments: Vec<ReviewCommentDto>,
    /// Secret address, only when the link is created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReviewLinkRequest {
    pub label: String,
    #[serde(default)]
    pub locale: Option<String>,
    pub days: u16,
}

/// What the client's page needs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientReviewDto {
    pub pages: Vec<ReviewPage>,
    pub space_name: String,
    pub path: String,
    pub revision: i32,
    pub review: ReviewLinkDto,
    pub session: PreviewSessionDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewPage {
    pub id: Uuid,
    pub path: String,
    pub locale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignReview {
    pub group: Uuid,
    pub page: ReviewPage,
    pub review: ReviewLinkDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientCommentRequest {
    pub author: String,
    pub message: String,
    #[serde(default)]
    pub block_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientDecisionRequest {
    pub author: String,
    pub decision: String,
    /// Revision the client read.
    pub revision: i32,
}

/// One finding of the report made before publication.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheckDto {
    /// `error` blocks the publication, `warning` is advice.
    pub severity: String,
    pub code: String,
    pub message: String,
    pub block_id: Option<Uuid>,
    pub field: Option<String>,
}

/// Changes to an A/B test; absent values are kept.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveExperimentRequest {
    /// Content holding the block, required the first time.
    #[serde(default)]
    pub content_id: Option<Uuid>,
    #[serde(default)]
    pub name: Option<String>,
    /// click, form, cart or order.
    #[serde(default)]
    pub goal: Option<String>,
    /// Percentage of visitors who see B (1 to 99).
    #[serde(default)]
    pub share: Option<i32>,
    #[serde(default)]
    pub note: Option<String>,
    /// start, pause or finish.
    #[serde(default)]
    pub action: Option<String>,
    /// With finish: a or b, shown to everyone at once.
    #[serde(default)]
    pub winner: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VariantResult {
    pub views: i64,
    pub goals: i64,
    pub value: f64,
    /// Results per visitor.
    pub rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DailyResult {
    pub day: String,
    pub views_a: i64,
    pub goals_a: i64,
    pub views_b: i64,
    pub goals_b: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentDto {
    /// Id of the `experiment` block.
    pub id: Uuid,
    pub content_id: Uuid,
    pub content_name: String,
    pub path: String,
    pub locale: String,
    pub name: String,
    pub goal: String,
    pub share: i32,
    /// draft, running, paused or ended.
    pub status: String,
    pub winner: Option<String>,
    pub note: String,
    #[serde(with = "time::serde::rfc3339::option", default)]
    pub started_at: Option<OffsetDateTime>,
    pub days: i64,
    pub a: VariantResult,
    pub b: VariantResult,
    /// Gain of B over A (0.12 = +12 %).
    pub lift: Option<f64>,
    pub confidence: f64,
    /// collecting, a, b or even.
    pub verdict: String,
    /// Visitors per variant to detect a gain of 20 %.
    pub needed: Option<u64>,
    pub daily: Vec<DailyResult>,
}

/// Anonymous count sent by a page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentEvent {
    pub variant: String,
    /// view, click, form, cart or order.
    pub event: String,
    #[serde(default)]
    pub value: Option<f64>,
}

/// Everything planned in a space, for the calendar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct CampaignsDto {
    pub campaigns: Vec<CampaignDto>,
    pub publications: Vec<PlannedPublication>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCampaignRequest {
    pub name: String,
    #[serde(with = "time::serde::rfc3339::option", default)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option", default)]
    pub ends_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmCampaignRequest {
    pub content_id: Uuid,
    pub locale: String,
    pub revision: i32,
    pub online_revision: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CampaignItemRequest {
    pub content_id: Uuid,
    #[serde(default)]
    pub locale: Option<String>,
    /// Default: the current draft.
    #[serde(default)]
    pub revision: Option<i32>,
    /// Puts the draft back to the version online once it is pinned.
    #[serde(default)]
    pub reset_draft: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublishRequest {
    #[serde(default)]
    pub locale: Option<String>,
    /// Exact revision number to publish.
    pub revision: i32,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PublishResult {
    pub content_id: Uuid,
    pub locale: String,
    pub published_version: Option<i32>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LocaleRequest {
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRequest {
    #[serde(default)]
    pub locale: Option<String>,
    pub revision: i32,
    #[serde(default)]
    pub expected_version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RevisionSummaryDto {
    pub id: Uuid,
    pub revision: i32,
    pub content_hash: String,
    pub author_kind: String,
    pub author: String,
    pub message: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub is_draft: bool,
    pub is_published: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RevisionDto {
    pub id: Uuid,
    pub revision: i32,
    pub locale: String,
    pub content_hash: String,
    pub author_kind: String,
    pub author: String,
    pub message: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub document: Document,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    pub from: i32,
    pub to: i32,
    pub summary: String,
    pub diff: DocumentDiff,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub valid: bool,
    pub issues: Vec<ValidationIssue>,
    pub asset_references: usize,
    pub content_references: usize,
    pub blocks: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTranslationRequest {
    pub source_locale: String,
    pub target_locale: String,
    #[serde(default)]
    pub path: Option<String>,
    /// Refuse (409) if the source draft is no longer at this version (assistant proposals).
    #[serde(default)]
    pub expected_source_version: Option<i32>,
}

// ---------------------------------------------------------------- delivery

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryContent {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub content_type: String,
    pub name: String,
    pub locale: String,
    pub path: String,
    pub revision: i32,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    pub content: serde_json::Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seo: Option<Seo>,
    pub alternates: Vec<Alternate>,
    pub references: References,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Alternate {
    pub locale: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct References {
    /// Published referenced contents (resolved up to the requested depth).
    pub contents: BTreeMap<Uuid, ReferencedContent>,
    pub assets: BTreeMap<Uuid, DeliveryAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReferencedContent {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub content_type: String,
    pub name: String,
    pub locale: String,
    pub path: String,
    pub revision: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<serde_json::Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryAsset {
    #[serde(default)]
    pub variants: Vec<ImageVariant>,
    pub id: Uuid,
    pub url: String,
    pub filename: String,
    pub mime: String,
    pub size: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub alt: Option<String>,
    /// Point to keep visible when the image is cropped (fractions). Absent = centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<FocusPoint>,
    pub attribution: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SitemapEntry {
    pub id: Uuid,
    pub locale: String,
    pub path: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub updated_at: Option<OffsetDateTime>,
    pub alternates: Vec<Alternate>,
}

// ---------------------------------------------------------------- assets

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImageVariant {
    pub mime: String,
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub size: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetDto {
    #[serde(default)]
    pub variants: Vec<ImageVariant>,
    #[serde(default)]
    pub variants_pending: bool,
    pub id: Uuid,
    pub filename: String,
    pub mime: Option<String>,
    pub size: Option<i64>,
    pub sha256: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub alt: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<FocusPoint>,
    pub attribution: Option<String>,
    pub folder_id: Option<Uuid>,
    pub status: String,
    pub rejection_reason: Option<String>,
    /// Authenticated management URL of the original.
    pub url: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PrepareUploadRequest {
    pub filename: String,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub size: Option<i64>,
    #[serde(default)]
    pub folder_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UploadTicket {
    pub asset: AssetDto,
    /// `PUT` the raw bytes here with header `X-Upload-Token`.
    pub upload_url: String,
    pub upload_token: String,
    pub max_bytes: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// Then `POST` here to verify and finalise.
    pub complete_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAssetRequest {
    pub alt: Option<BTreeMap<String, String>>,
    /// `null` puts the focal point back to the centre.
    #[serde(default, with = "double_option")]
    pub focus: Option<Option<FocusPoint>>,
    #[serde(default, with = "double_option")]
    pub attribution: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub folder_id: Option<Option<Uuid>>,
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetUsage {
    pub content_id: Uuid,
    pub locale: String,
    pub published: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetFolderDto {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
}

// ---------------------------------------------------------------- preview

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePreviewSessionRequest {
    pub content_id: Uuid,
    #[serde(default)]
    pub locale: Option<String>,
    /// Shows the page as it will be during this campaign.
    #[serde(default)]
    pub campaign_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSessionDto {
    pub session_id: Uuid,
    /// Short-lived bearer token for `/preview/v1`. Sent to the site by postMessage only.
    pub token: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub space_id: Uuid,
    pub space: String,
    pub content_id: Uuid,
    pub locale: String,
    pub path: String,
    /// Iframe URL (no secret inside).
    pub preview_url: Option<String>,
    pub allowed_origins: Vec<String>,
}

// ---------------------------------------------------------------- webhooks

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebhookDto {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub events: Vec<String>,
    pub active: bool,
    pub secret_version: i32,
    pub allow_private_network: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWebhookRequest {
    pub name: String,
    pub url: String,
    pub events: Vec<String>,
    #[serde(default)]
    pub allow_private_network: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateWebhookRequest {
    pub name: Option<String>,
    pub url: Option<String>,
    pub events: Option<Vec<String>>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebhookWithSecret {
    pub webhook: WebhookDto,
    /// Signing secret, shown once (derived, never stored).
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebhookDeliveryDto {
    pub id: Uuid,
    pub webhook_id: Uuid,
    pub event_id: Uuid,
    pub event_type: String,
    pub status: String,
    pub attempts: i32,
    pub last_status_code: Option<i32>,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub next_attempt_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub delivered_at: Option<OffsetDateTime>,
}

// ---------------------------------------------------------------- audit, approvals, dashboard

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AuditEventDto {
    pub id: Uuid,
    pub actor_kind: String,
    pub actor_id: Option<Uuid>,
    pub actor: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub request_id: Option<String>,
    pub changes: Value,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PublicationRequestDto {
    pub id: Uuid,
    pub content_id: Uuid,
    pub content_name: String,
    pub locale: String,
    pub revision: i32,
    pub revision_id: Uuid,
    pub content_hash: String,
    pub requested_by_kind: String,
    pub requested_by: String,
    pub note: Option<String>,
    pub status: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub decided_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePublicationRequest {
    pub content_id: Uuid,
    #[serde(default)]
    pub locale: Option<String>,
    pub revision: i32,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecidePublicationRequest {
    /// approve | reject
    pub decision: String,
    /// Publish immediately after approval (requires content:publish).
    #[serde(default)]
    pub publish: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SpaceStatsDto {
    pub contents: i64,
    pub drafts: i64,
    pub changed: i64,
    pub published_week: i64,
    pub pending_requests: i64,
    pub failed_jobs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DashboardDto {
    pub stats: SpaceStatsDto,
    pub recent: Vec<ContentSummaryDto>,
    pub requests: Vec<PublicationRequestDto>,
    pub failures: Vec<WebhookDeliveryDto>,
    pub activity: Vec<AuditEventDto>,
}

// ---------------------------------------------------------------- export / import

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub dry_run: bool,
    pub components_created: Vec<String>,
    pub components_versioned: Vec<String>,
    pub components_unchanged: Vec<String>,
    pub contents_created: usize,
    pub contents_updated: usize,
    pub id_map: BTreeMap<Uuid, Uuid>,
    pub conflicts: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryblokReport {
    #[serde(default)]
    pub updates: Vec<String>,
    #[serde(default)]
    pub protected: Vec<String>,
    #[serde(default)]
    pub baselines: Vec<String>,
    pub applied: bool,
    pub confirmation: Option<String>,
    pub mapping: BTreeMap<String, String>,
    pub new_components: Vec<String>,
    pub stories: usize,
    pub skipped: usize,
    pub translations: usize,
    pub folders: usize,
    pub assets: usize,
    pub links: usize,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

/// Serde helper distinguishing "absent" from "null" for PATCH semantics.
pub mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(
        v: &Option<Option<T>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match v {
            None => s.serialize_none(),
            Some(inner) => inner.serialize(s),
        }
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Ok(Some(Option::<T>::deserialize(d)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_option_patch() {
        let a: UpdateFolderRequest = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert_eq!(a.parent_id, None);
        let b: UpdateFolderRequest = serde_json::from_str(r#"{"parentId":null}"#).unwrap();
        assert_eq!(b.parent_id, Some(None));
    }

    #[test]
    fn save_request_with_operations() {
        let r: SaveRevisionRequest = serde_json::from_value(serde_json::json!({
            "expectedVersion": 7,
            "operations": [{"op":"set_field","block_id":"0193f6c2-7a1e-7c3b-9a1e-000000000001","field":"title","value":"x"}],
            "dryRun": true
        }))
        .unwrap();
        assert_eq!(r.operations.len(), 1);
        assert!(r.dry_run);
    }
}

// ---------------------------------------------------------------- commerce (ADR-010)

/// Shop connected to a space. The access key is write-only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommerceDto {
    pub provider: String,
    pub store_url: String,
    pub has_access_key: bool,
    #[serde(default)]
    pub allow_private_network: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PutCommerceRequest {
    /// `shopware` or `prestashop`.
    pub provider: String,
    /// Storefront base URL, e.g. `https://shop.example.com`.
    pub store_url: String,
    /// Store API access key of the sales channel. Omitted: keep the current one.
    #[serde(default)]
    pub access_key: Option<String>,
    #[serde(default)]
    pub allow_private_network: bool,
}

/// A product found in the connected shop, for the product picker.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommerceProductDto {
    pub provider: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub product_number: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
    /// Unit price in the sales channel's default currency, for the picker only.
    #[serde(default)]
    pub price: Option<f64>,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub stock: Option<i64>,
    /// Variants found for the same parent product (the first one is referenced).
    #[serde(default)]
    pub variants: u32,
}

/// A category of the connected shop, for the category picker.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommerceCategoryDto {
    pub provider: String,
    pub id: String,
    pub name: String,
    /// Breadcrumb without the root, e.g. `Clothing › Women`.
    pub path: String,
}
