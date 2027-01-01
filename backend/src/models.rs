use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthUser {
    pub id: u32,
    pub email: String,
    pub display_name: String,
    pub is_admin: bool,
    #[serde(default)]
    pub via_agent: bool,
    #[serde(default)]
    pub token_project_scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorPrefs {
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    #[serde(default = "default_tab_size")]
    pub tab_size: u8,
    #[serde(default = "default_true")]
    pub auto_compile: bool,
    #[serde(default = "default_true")]
    pub word_wrap: bool,
}

fn default_font_size() -> u16 { 14 }
fn default_tab_size() -> u8 { 2 }
fn default_true() -> bool { true }

impl Default for EditorPrefs {
    fn default() -> Self {
        Self {
            font_size: 14,
            tab_size: 2,
            auto_compile: true,
            word_wrap: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub user_id: u32,
    pub email: String,
    pub display_name: String,
    pub theme_pref: String,
    pub editor_prefs: EditorPrefs,
    pub last_seen_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeResponse {
    pub id: u32,
    pub email: String,
    pub display_name: String,
    pub is_admin: bool,
    pub theme_pref: String,
    pub editor_prefs: EditorPrefs,
    pub greeting: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberRole {
    Owner,
    Editor,
    Viewer,
}

impl MemberRole {
    pub fn can_edit(&self) -> bool {
        matches!(self, MemberRole::Owner | MemberRole::Editor)
    }

    pub fn is_owner(&self) -> bool {
        matches!(self, MemberRole::Owner)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub description: String,
    pub owner_id: u32,
    pub compiler: String,
    pub main_file: String,
    pub template_code: Option<String>,
    pub storage_bytes: i64,
    pub last_build_id: Option<String>,
    pub is_archived: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub role: Option<MemberRole>,
    #[serde(default)]
    pub member_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMember {
    pub project_id: String,
    pub user_id: u32,
    pub display_name: String,
    pub email: String,
    pub role: MemberRole,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub kind: String, // "file" | "dir"
    pub size: u64,
    pub is_text: bool,
    pub is_image: bool,
    pub modified_at: i64,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub children: Vec<FileNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub project_id: String,
    pub created_by: u32,
    pub creator_name: String,
    pub label: String,
    pub trigger_type: String, // "manual" | "auto_compile"
    pub archive_path: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedLogEntry {
    pub level: String, // "error" | "warning" | "badbox"
    pub file: Option<String>,
    pub line: Option<u32>,
    pub message: String,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompileJob {
    pub id: String,
    pub project_id: String,
    pub triggered_by: u32,
    pub status: String, // queued | running | success | failed | cancelled | timeout
    pub compiler: String,
    pub main_file: String,
    pub duration_ms: i32,
    pub error_count: i32,
    pub warning_count: i32,
    pub parsed_logs: Vec<ParsedLogEntry>,
    pub raw_log: String,
    pub pdf_artifact_path: Option<String>,
    pub synctex_artifact_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub queue_position: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateMeta {
    pub code: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub compiler: String,
    pub main_file: String,
    pub badge: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordCountResult {
    pub chinese_chars: u64,
    pub english_words: u64,
    pub total_words: u64,
    pub headers_words: u64,
    pub captions_words: u64,
    pub math_inline: u64,
    pub math_display: u64,
    pub method: String, // "texcount" | "builtin"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTexPdfTarget {
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub v: f64,
    pub w: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTexSourceTarget {
    pub file: String,
    pub line: u32,
    pub column: u32,
}
