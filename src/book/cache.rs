use crate::annotations::AnnotationManager;
use crate::layout::{AssetDeliveryStrategy, RenditionLayout};
use crate::locations::Locations;
use crate::nav::{Landmark, NavPoint, PageListItem};
use crate::section::Section;
use ahash::AHashMap;
use std::collections::VecDeque;

pub(crate) const MAX_RENDER_CACHE_ENTRIES: usize = 64;
pub(crate) const MAX_HYDRATED_CACHE_ENTRIES: usize = 128;

/// Key for an entry in [`super::Book`]'s bounded render cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RenderCacheKey {
    /// Spine index of the section this rendering belongs to.
    pub index: usize,
    /// Value of `Book::layout.allow_scripted_content` when the rendering was produced.
    pub allow_scripted_content: bool,
    /// Asset delivery strategy used when the rendering was produced.
    pub asset_delivery: AssetDeliveryStrategy,
    /// Whether RTL `dir="rtl"` injection was active.
    pub is_rtl: bool,
    /// Number of `before_display_hooks` that were applied.
    pub hook_count: usize,
    /// Length of the section's `raw_html`, so a changed source never hits a stale entry.
    pub source_len: usize,
}

/// Bounded FIFO render cache for processed section HTML.
#[derive(Default, Clone)]
pub(crate) struct RenderCache {
    pub(crate) entries: AHashMap<RenderCacheKey, String>,
    order: VecDeque<RenderCacheKey>,
}

impl RenderCache {
    pub(crate) fn get(&self, key: &RenderCacheKey) -> Option<&String> {
        self.entries.get(key)
    }

    pub(crate) fn insert(&mut self, key: RenderCacheKey, value: String) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key, value);
            return;
        }
        while self.entries.len() >= MAX_RENDER_CACHE_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key);
        self.entries.insert(key, value);
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Bounded FIFO cache for lazily-hydrated raw section data, preventing repeated
/// decompression of the same spine entry from exhausting `EpubArchive::lazy_budget`.
#[derive(Default, Clone)]
pub(crate) struct HydratedSectionCache {
    pub(crate) entries: AHashMap<usize, Section>,
    order: VecDeque<usize>,
}

impl HydratedSectionCache {
    pub(crate) fn get(&self, index: usize) -> Option<&Section> {
        self.entries.get(&index)
    }

    pub(crate) fn insert(&mut self, index: usize, section: Section) {
        if self.entries.contains_key(&index) {
            self.entries.insert(index, section);
            return;
        }
        while self.entries.len() >= MAX_HYDRATED_CACHE_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(index);
        self.entries.insert(index, section);
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Serializable cache representation of a `Book` state for `zstd` compressed state caching.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BookCacheState {
    pub opf: crate::opf::OpfPackage,
    pub toc: Vec<NavPoint>,
    pub landmarks: Vec<Landmark>,
    pub page_list: Vec<PageListItem>,
    pub sections: Vec<Section>,
    pub locations: Locations,
    pub layout: RenditionLayout,
    pub archive_files: AHashMap<String, Vec<u8>>,
    pub annotations: AnnotationManager,
    pub media_overlays: AHashMap<String, crate::media_overlay::MediaOverlayPackage>,
}
