//! ساختارهای مشترک Serde سازگار با TypeScript (src/types/*.ts).
//!
//! تمام ساختارها با `rename_all = "camelCase"` سریال می‌شوند تا دقیقاً همان
//! قرارداد فعلی رابط کاربری React حفظ شود و تغییری در فرانت‌اند لازم نباشد.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    #[default]
    Movie,
    Series,
    Animation,
}

impl MediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaType::Movie => "movie",
            MediaType::Series => "series",
            MediaType::Animation => "animation",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        match raw {
            "series" => MediaType::Series,
            "animation" => MediaType::Animation,
            _ => MediaType::Movie,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationFormat {
    Movie,
    Series,
}

impl AnimationFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            AnimationFormat::Movie => "movie",
            AnimationFormat::Series => "series",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw.trim() {
            "movie" => Some(AnimationFormat::Movie),
            "series" => Some(AnimationFormat::Series),
            _ => None,
        }
    }
}

/// شش کلاس نهایی کتابخانه؛ نمای مشتق از `media_type` + `animation_format` +
/// `is_anime` و نه یک سیستم کلاس‌بندی دوم.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    #[serde(alias = "movie")]
    LiveActionMovie,
    #[serde(alias = "series")]
    LiveActionSeries,
    AnimatedMovie,
    AnimatedSeries,
    AnimeMovie,
    AnimeSeries,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaKind::LiveActionMovie => "movie",
            MediaKind::LiveActionSeries => "series",
            MediaKind::AnimatedMovie => "animation_movie",
            MediaKind::AnimatedSeries => "animation_series",
            MediaKind::AnimeMovie => "anime_movie",
            MediaKind::AnimeSeries => "anime_series",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "movie" | "live_action_movie" => Some(MediaKind::LiveActionMovie),
            "series" | "live_action_series" => Some(MediaKind::LiveActionSeries),
            "animation_movie" | "animated_movie" => Some(MediaKind::AnimatedMovie),
            "animation_series" | "animated_series" => Some(MediaKind::AnimatedSeries),
            "anime_movie" => Some(MediaKind::AnimeMovie),
            "anime_series" => Some(MediaKind::AnimeSeries),
            _ => None,
        }
    }

    pub fn parts(self) -> (MediaType, Option<AnimationFormat>, bool) {
        match self {
            MediaKind::LiveActionMovie => (MediaType::Movie, None, false),
            MediaKind::LiveActionSeries => (MediaType::Series, None, false),
            MediaKind::AnimatedMovie => (
                MediaType::Animation,
                Some(AnimationFormat::Movie),
                false,
            ),
            MediaKind::AnimatedSeries => (
                MediaType::Animation,
                Some(AnimationFormat::Series),
                false,
            ),
            MediaKind::AnimeMovie => {
                (MediaType::Animation, Some(AnimationFormat::Movie), true)
            }
            MediaKind::AnimeSeries => {
                (MediaType::Animation, Some(AnimationFormat::Series), true)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveCategoryKey {
    Movie,
    Series,
    AnimationMovie,
    AnimationSeries,
}

impl DriveCategoryKey {
    pub fn as_str(&self) -> &'static str {
        match self {
            DriveCategoryKey::Movie => "movie",
            DriveCategoryKey::Series => "series",
            DriveCategoryKey::AnimationMovie => "animation_movie",
            DriveCategoryKey::AnimationSeries => "animation_series",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "movie" => Some(DriveCategoryKey::Movie),
            "series" => Some(DriveCategoryKey::Series),
            "animation_movie" => Some(DriveCategoryKey::AnimationMovie),
            "animation_series" => Some(DriveCategoryKey::AnimationSeries),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CastMember {
    pub name: String,
    pub character: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SeasonInfo {
    pub season_number: u32,
    pub episode_count: u32,
    pub folder_name: Option<String>,
    pub episode_files: Option<Vec<String>>,
    /// مسیر مطلق پوشه فصل روی دیسک پس از مرتب‌سازی.
    pub folder_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaFileMeta {
    pub primary_file_name: Option<String>,
    pub total_size_bytes: Option<u64>,
    pub format: Option<String>,
    pub source_path_hint: Option<String>,
    pub season_folders_count: Option<u32>,
    pub imported_at: Option<i64>,
    /// مسیر مطلق فایل ویدیویی اصلی پس از انتقال (برای پیدا کردن سریع و قطعی).
    pub primary_file_path: Option<String>,
    pub poster_path: Option<String>,
    /// Disk state for `poster_path` (local_available, missing, offline_volume, ...).
    #[serde(default)]
    pub poster_state: Option<String>,
    pub trailer_path: Option<String>,
    /// Disk state for `trailer_path`.
    #[serde(default)]
    pub trailer_state: Option<String>,
    pub metadata_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaItem {
    pub id: String,
    pub media_type: MediaType,
    pub animation_format: Option<AnimationFormat>,
    pub title: String,
    pub original_title: Option<String>,
    pub year: Option<i64>,
    pub rating: f64,
    /// رده سنی (مثل `PG`, `TV-Y7` یا «همه سنین») برای مسیریابی کودکانه.
    pub age_rating: Option<String>,
    /// آیا محتوا مناسب کودکان است (جدا از محتوای بزرگسال در مسیر و هارد).
    pub is_kids: bool,
    /// سریالی که تعداد قسمت‌های ثبت‌شده کمتر از تعداد اعلام‌شده است.
    pub needs_review: bool,
    pub runtime: Option<i64>,
    pub seasons_count: Option<i64>,
    pub episodes_count: Option<i64>,
    pub seasons: Vec<SeasonInfo>,
    pub director: String,
    pub cast: Vec<CastMember>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub overview: String,
    pub poster_url: String,
    pub backdrop_url: Option<String>,
    pub trailer_url: String,
    pub folder_name: Option<String>,
    pub source_html_name: Option<String>,
    pub media_files: Option<MediaFileMeta>,
    /// مسیر واقعی فایل یا پوشه روی دیسک (برای انتقال اتمیک).
    pub source_path: Option<String>,
    pub drive_id: Option<String>,
    pub target_folder_path: Option<String>,
    pub organization_status: Option<String>,
    pub tmdb_id: Option<i64>,
    pub custom_order: i64,
    pub notes: Option<String>,
    /// Series identity extension (additive, nullable for existing movie records).
    pub series_id: Option<String>,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub episode_numbers: Option<Vec<i64>>,
    pub episode_date: Option<String>,
    pub episode_title: Option<String>,
    /// `episode` | `movie` | `extra` | `unknown`.
    pub media_role: Option<String>,
    /// زیرشاخه انیمه در کنار media_type=animation و animation_format.
    #[serde(default)]
    pub is_anime: bool,
    /// اصلاح دستی کاربر؛ همیشه بر کلاس‌بندی خودکار اولویت دارد.
    #[serde(default)]
    pub classification_override: Option<MediaKind>,
    pub created_at: i64,
}

impl MediaItem {
    /// شش کلاس نهایی را از فیلدهای موجود می‌سازد.
    pub fn media_kind(&self) -> MediaKind {
        if self.media_type == MediaType::Animation {
            let series = self.animation_format == Some(AnimationFormat::Series)
                || (self.animation_format.is_none() && !self.seasons.is_empty());
            match (series, self.is_anime) {
                (true, true) => MediaKind::AnimeSeries,
                (true, false) => MediaKind::AnimatedSeries,
                (false, true) => MediaKind::AnimeMovie,
                (false, false) => MediaKind::AnimatedMovie,
            }
        } else if self.media_type == MediaType::Series {
            MediaKind::LiveActionSeries
        } else {
            MediaKind::LiveActionMovie
        }
    }

    pub fn organization_status_or_default(&self) -> String {
        match self.organization_status.as_deref() {
            Some("ready") => "ready".to_string(),
            Some("moved") => "moved".to_string(),
            Some("unassigned") => "unassigned".to_string(),
            _ => "unassigned".to_string(),
        }
    }

    pub fn total_size_bytes(&self) -> u64 {
        self.media_files
            .as_ref()
            .and_then(|m| m.total_size_bytes)
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ActorProfile {
    pub id: String,
    pub name: String,
    pub original_name: Option<String>,
    pub photo_url: String,
    pub bio: String,
    pub nationality: Option<String>,
    pub tmdb_person_id: Option<i64>,
    pub custom_order: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageDrive {
    pub id: String,
    pub name: String,
    /// مسیر ریشه واقعی روی دیسک، مثل `D:\CinemaArchive`
    pub root_label: String,
    /// قرارداد فرانت‌اند `capacityGB` است؛ camelCase خودکار `capacityGb` می‌سازد
    /// که در TypeScript تعریف نشده و صفحه هاردها را با مقدار undefined می‌شکست.
    #[serde(rename = "capacityGB", alias = "capacityGb")]
    pub capacity_gb: f64,
    #[serde(rename = "usedGB", alias = "usedGb")]
    pub used_gb: f64,
    pub allowed_categories: Vec<DriveCategoryKey>,
    pub preferred_countries: Vec<String>,
    pub path_template: String,
    pub is_default: Option<bool>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingPlan {
    pub drive: Option<StorageDrive>,
    pub category_key: DriveCategoryKey,
    pub relative_folder_path: String,
    pub full_display_path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteProfileSelectors {
    pub title: String,
    pub original_title: String,
    pub media_type: String,
    pub poster_selector: String,
    pub cast: String,
    pub director: String,
    pub genres: String,
    pub countries: String,
    pub year: String,
    pub rating: String,
    pub overview: String,
    pub trailer_selector: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteTypeKeywords {
    pub movie: String,
    pub series: String,
    pub animation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteProfile {
    pub id: String,
    pub name: String,
    pub url_signature: String,
    pub selectors: SiteProfileSelectors,
    pub poster_file_pattern: String,
    pub type_keywords: SiteTypeKeywords,
    pub updated_at: i64,
}

/// پاسخ یکپارچه `load_app_snapshot` — کل وضعیت پایدار برنامه در یک رفت‌وبرگشت IPC.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub library: Vec<MediaItem>,
    pub drives: Vec<StorageDrive>,
    pub actors: Vec<ActorProfile>,
    pub site_profiles: Vec<SiteProfile>,
}

/// فیلتر جستجوی آرشیو (پارامتر `search_media`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaFilter {
    pub query: Option<String>,
    pub media_type: Option<MediaType>,
    pub genre: Option<String>,
    pub country: Option<String>,
    pub actor_name: Option<String>,
    pub drive_id: Option<String>,
    pub organization_status: Option<String>,
    pub sort_field: Option<String>,
    pub sort_direction: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}
