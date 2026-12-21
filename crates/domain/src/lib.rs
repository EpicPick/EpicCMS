//! EpicCMS domain layer.
//!
//! Pure business rules: identifiers, roles and scopes, dynamic component schemas,
//! content documents and their validation, structured richtext, block operations and
//! structural diffs. This crate performs no IO and knows nothing about HTTP, SQL,
//! storage, MCP or the UI.
#![forbid(unsafe_code)]

pub mod assistant;
pub mod auth;
pub mod compatibility;
pub mod diff;
pub mod document;
pub mod experiment;
pub mod hash;
pub mod library;
pub mod ops;
pub mod richtext;
pub mod saved;
pub mod schema;
pub mod storyblok;
pub mod style;
pub mod templates;
pub mod text;
pub mod translation;
pub mod typescript;
pub mod workflow;

pub use document::{Block, Document, Seo, ValidationIssue};
pub use schema::{ComponentKind, ComponentSchema, FieldDef, FieldKind};

/// Hard limits that protect the system from oversized documents.
pub mod limits {
    /// Maximum number of blocks in one document (all depths).
    pub const MAX_BLOCKS: usize = 500;
    /// Maximum nesting depth of blocks/objects.
    pub const MAX_DEPTH: usize = 8;
    /// Maximum number of fields in a component schema.
    pub const MAX_FIELDS: usize = 80;
    /// Maximum serialized size of a document, in bytes.
    pub const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;
    /// Maximum length of any text value, in characters.
    pub const MAX_TEXT_CHARS: usize = 100_000;
    /// Maximum serialized size of a custom field value, in bytes.
    pub const MAX_CUSTOM_BYTES: usize = 32 * 1024;
}
