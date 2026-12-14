//! Validated browser setting value types (languages, coordinates, fonts, media).

use serde::{Deserialize, Serialize};

use crate::browser::tables::fonts_of;
use crate::names::Locale;

use super::{BrowserOs, LANGUAGES_MAX, MEDIA_MAX, SettingError};

/// `de` or `de-DE`, for a language (and region) the machine has a locale of.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LanguageTag(String);

impl LanguageTag {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The language and, when given, the region: `de-DE` → ("de", Some("DE")).
    pub fn parts(&self) -> (&str, Option<&str>) {
        match self.0.split_once('-') {
            Some((l, r)) => (l, Some(r)),
            None => (&self.0, None),
        }
    }

    /// The tag of a machine's locale: `de_DE.UTF-8` → `de-DE`; `C.UTF-8` → `en`.
    pub fn of_locale(locale: &Locale) -> Self {
        let base = locale.as_str().split(['.', '@']).next().unwrap_or_default();
        match base.split_once('_') {
            Some((l, r)) if !l.is_empty() && !r.is_empty() => Self(format!("{l}-{r}")),
            _ if base.len() == 2 => Self(base.to_owned()),
            _ => Self("en".to_owned()),
        }
    }
}

impl TryFrom<String> for LanguageTag {
    type Error = SettingError;
    fn try_from(s: String) -> Result<Self, SettingError> {
        let (lang, region) = s
            .split_once('-')
            .map_or((s.as_str(), None), |(l, r)| (l, Some(r)));
        let lang_ok = (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_lowercase());
        let region_ok = region.is_none_or(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase()));
        let known = || {
            Locale::known().any(|l| {
                let base = l.split('.').next().unwrap_or_default();
                match region {
                    Some(r) => base == format!("{lang}_{r}"),
                    None => base.split('_').next() == Some(lang),
                }
            })
        };
        if lang_ok && region_ok && known() {
            Ok(Self(s))
        } else {
            Err(SettingError::Language)
        }
    }
}

impl From<LanguageTag> for String {
    fn from(t: LanguageTag) -> Self {
        t.0
    }
}

/// The languages a page is told, in order: the first is the browser's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<LanguageTag>", into = "Vec<LanguageTag>")]
pub struct Languages(Vec<LanguageTag>);

impl Languages {
    pub fn tags(&self) -> &[LanguageTag] {
        &self.0
    }

    /// What a browser set to a locale sends: the tag, its base language, plus
    /// `en-US` and `en` fallback for non-English locales (matching stock Firefox).
    pub fn of_locale(locale: &Locale) -> Self {
        let tag = LanguageTag::of_locale(locale);
        let mut tags = vec![tag.clone()];
        let (lang, region) = tag.parts();
        if region.is_some() {
            tags.push(LanguageTag(lang.to_owned()));
        }
        if lang != "en" {
            tags.push(LanguageTag("en-US".to_owned()));
            tags.push(LanguageTag("en".to_owned()));
        }
        Self(tags)
    }
}

impl TryFrom<Vec<LanguageTag>> for Languages {
    type Error = SettingError;
    fn try_from(tags: Vec<LanguageTag>) -> Result<Self, SettingError> {
        let unique = tags.iter().enumerate().all(|(i, t)| !tags[..i].contains(t));
        if !tags.is_empty() && tags.len() <= LANGUAGES_MAX && unique {
            Ok(Self(tags))
        } else {
            Err(SettingError::Language)
        }
    }
}

impl From<Languages> for Vec<LanguageTag> {
    fn from(l: Languages) -> Self {
        l.0
    }
}

/// Millionths of a degree in a place: an exact value, kept as the person typed it.
const MICRO: f64 = 1_000_000.0;

/// A position on the Earth, to a millionth of a degree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawPoint", into = "RawPoint")]
pub struct GeoPoint {
    lat: i32,
    lon: i32,
}

#[derive(Serialize, Deserialize)]
struct RawPoint {
    lat: f64,
    lon: f64,
}

impl GeoPoint {
    #[allow(clippy::cast_possible_truncation, reason = "checked to be within ±180°")]
    pub fn new(lat: f64, lon: f64) -> Result<Self, SettingError> {
        if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
            Ok(Self {
                lat: (lat * MICRO).round() as i32,
                lon: (lon * MICRO).round() as i32,
            })
        } else {
            Err(SettingError::Position)
        }
    }

    pub fn degrees(self) -> (f64, f64) {
        (f64::from(self.lat) / MICRO, f64::from(self.lon) / MICRO)
    }
}

impl TryFrom<RawPoint> for GeoPoint {
    type Error = SettingError;
    fn try_from(r: RawPoint) -> Result<Self, SettingError> {
        Self::new(r.lat, r.lon)
    }
}

impl From<GeoPoint> for RawPoint {
    fn from(p: GeoPoint) -> Self {
        let (lat, lon) = p.degrees();
        Self { lat, lon }
    }
}

/// The font groups a machine installs beside the fonts every one of its system
/// has (`LibreOffice`'s, a distribution's languages, Office's, …), by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct FontGroups(Vec<String>);

impl FontGroups {
    pub fn ids(&self) -> &[String] {
        &self.0
    }

    /// Every group a machine of `os` installs, in the table's order.
    pub fn of(os: BrowserOs) -> impl Iterator<Item = &'static str> {
        fonts_of(os).groups.iter().map(|g| g.id.as_str())
    }

    /// Every group is one a machine of `os` installs.
    pub fn fit(&self, os: BrowserOs) -> bool {
        self.0.iter().all(|i| Self::of(os).any(|g| g == i))
    }
}

impl TryFrom<Vec<String>> for FontGroups {
    type Error = SettingError;
    fn try_from(ids: Vec<String>) -> Result<Self, SettingError> {
        let known = ids
            .iter()
            .all(|i| BrowserOs::ALL.iter().any(|os| Self::of(*os).any(|g| g == i)));
        let unique = ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id));
        if known && unique {
            Ok(Self(ids))
        } else {
            Err(SettingError::Fonts)
        }
    }
}

impl From<FontGroups> for Vec<String> {
    fn from(g: FontGroups) -> Self {
        g.0
    }
}

/// How many microphones, cameras and speakers pages see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawMedia", into = "RawMedia")]
pub struct Media {
    mics: u8,
    cams: u8,
    speakers: u8,
}

#[derive(Serialize, Deserialize)]
struct RawMedia {
    mics: u8,
    cams: u8,
    speakers: u8,
}

impl Media {
    /// A sound card's microphone and output, no camera.
    pub const AUTO: Self = Self {
        mics: 1,
        cams: 0,
        speakers: 1,
    };

    pub fn new(mics: u8, cams: u8, speakers: u8) -> Result<Self, SettingError> {
        if [mics, cams, speakers].iter().all(|n| *n <= MEDIA_MAX) {
            Ok(Self { mics, cams, speakers })
        } else {
            Err(SettingError::Media)
        }
    }

    pub const fn counts(self) -> (u8, u8, u8) {
        (self.mics, self.cams, self.speakers)
    }
}

impl TryFrom<RawMedia> for Media {
    type Error = SettingError;
    fn try_from(r: RawMedia) -> Result<Self, SettingError> {
        Self::new(r.mics, r.cams, r.speakers)
    }
}

impl From<Media> for RawMedia {
    fn from(m: Media) -> Self {
        Self {
            mics: m.mics,
            cams: m.cams,
            speakers: m.speakers,
        }
    }
}
