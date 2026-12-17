pub mod local;
pub mod photokit;

#[derive(Debug, Clone)]
pub struct MediaDescriptor {
    pub source_type: String,
    pub source_root: String,
    pub external_id: String,
    pub filename: String,
    pub format_ext: String,
    pub media_type: String,
    pub is_cloud_only: bool,
    pub file_size: i64,
    pub duration: f64,
    pub mtime: i64,
    pub taken_at: i64,
    pub width: i32,
    pub height: i32,
    pub media_subtypes: u32,
    pub content_id: Option<String>,
}

/// 统一数据源 Trait，屏蔽本地文件系统与 macOS PhotoKit 系统相册的差异。
pub trait MediaSource: Send + Sync {
    fn source_type(&self) -> &'static str;
    fn source_id(&self) -> String;
    fn display_name(&self) -> String;
    fn enumerate(&self) -> Result<Vec<MediaDescriptor>, String>;
}
