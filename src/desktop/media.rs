//! Images and videos shown in the preview. Images load off the UI thread from
//! disk or the network and animate (GIF, APNG, WebP); videos play through
//! Rune's native player.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use md::nav::percent_decode;
use rune::{Image, ImageCache, ImageLimits, Player, Waker};

/// Animations whose decoded frames would take more than this stream from the
/// encoded bytes instead of staying in memory, so long GIFs keep moving.
const STREAM_ANIMATIONS_OVER: u64 = 64 << 20;

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "webm"];

#[derive(Clone)]
pub enum Media {
    Image(Image),
    Video(Player),
}

enum Slot {
    Loading,
    Ready(Media),
    Failed,
}

pub struct MediaStore {
    cache: Arc<ImageCache>,
    waker: Waker,
    slots: Arc<Mutex<HashMap<String, Slot>>>,
}

impl MediaStore {
    pub fn new(waker: Waker) -> Self {
        Self {
            cache: Arc::new(ImageCache::new(waker.clone())),
            waker,
            slots: Arc::default(),
        }
    }

    /// Forget everything so edited files load again. Dropping the players
    /// stops any video that is playing.
    pub fn clear(&self) {
        self.slots.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// The media at `dest`, relative to `base_dir`. `None` while it loads or
    /// when it can't be shown.
    pub fn get(&self, dest: &str, base_dir: &Path) -> Option<Media> {
        let source = Source::resolve(dest, base_dir)?;
        let key = source.key();
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        match slots.get(&key) {
            Some(Slot::Ready(media)) => return Some(media.clone()),
            Some(Slot::Loading | Slot::Failed) => return None,
            None => {}
        }
        if source.is_video() {
            let player = match &source {
                Source::Local(path) => Player::file(path),
                Source::Remote(url) => Player::url(url.clone()),
            };
            player.set_looping(true);
            player.set_waker(self.waker.clone());
            slots.insert(key, Slot::Ready(Media::Video(player.clone())));
            return Some(Media::Video(player));
        }
        slots.insert(key.clone(), Slot::Loading);
        drop(slots);
        self.spawn_image(key, source);
        None
    }

    fn spawn_image(&self, key: String, source: Source) {
        let cache = Arc::clone(&self.cache);
        let slots = Arc::clone(&self.slots);
        let waker = self.waker.clone();
        thread::spawn(move || {
            let slot = match source.read() {
                Some(bytes) => Slot::Ready(Media::Image(cache.load_with_limits(
                    bytes,
                    ImageLimits::new().with_stream_animations_over(STREAM_ANIMATIONS_OVER),
                ))),
                None => Slot::Failed,
            };
            let mut slots = slots.lock().unwrap_or_else(|e| e.into_inner());
            // A clear while this loaded means the note changed: drop the result.
            if let Some(current @ Slot::Loading) = slots.get_mut(&key) {
                *current = slot;
                drop(slots);
                waker();
            }
        });
    }
}

#[derive(Debug, PartialEq)]
enum Source {
    Local(std::path::PathBuf),
    Remote(String),
}

impl Source {
    /// Local paths resolve relative to the note, including escaped spaces.
    fn resolve(dest: &str, base_dir: &Path) -> Option<Self> {
        let dest = dest.trim();
        if dest.starts_with("http://") || dest.starts_with("https://") {
            return Some(Self::Remote(dest.to_owned()));
        }
        if dest.is_empty() || dest.starts_with("data:") {
            return None;
        }
        let path = base_dir.join(percent_decode(dest));
        path.is_file().then_some(Self::Local(path))
    }

    fn key(&self) -> String {
        match self {
            Self::Local(path) => path.to_string_lossy().into_owned(),
            Self::Remote(url) => url.clone(),
        }
    }

    fn is_video(&self) -> bool {
        let name = match self {
            Self::Local(path) => path.to_string_lossy().into_owned(),
            Self::Remote(url) => url.split(['?', '#']).next().unwrap_or(url).to_owned(),
        };
        is_video_name(&name)
    }

    fn read(&self) -> Option<Vec<u8>> {
        match self {
            Self::Local(path) => std::fs::read(path).ok(),
            Self::Remote(url) => md::fetch_remote(url),
        }
    }
}

fn is_video_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            VIDEO_EXTENSIONS
                .iter()
                .any(|video| ext.eq_ignore_ascii_case(video))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_resolve_local_files_and_remote_urls() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert_eq!(
            Source::resolve("README%2Emd", &folder),
            Some(Source::Local(folder.join("README.md")))
        );
        assert_eq!(
            Source::resolve(" https://example.org/a.gif ", &folder),
            Some(Source::Remote("https://example.org/a.gif".into()))
        );
        assert_eq!(Source::resolve("missing-image.png", &folder), None);
        assert_eq!(Source::resolve("data:image/png;base64,AA", &folder), None);
    }

    #[test]
    fn videos_are_recognised_by_extension() {
        assert!(Source::Local("clip.MP4".into()).is_video());
        assert!(Source::Remote("https://x.org/demo.mov?raw=true".into()).is_video());
        assert!(!Source::Local("spin.gif".into()).is_video());
        assert!(!Source::Remote("https://x.org/watch".into()).is_video());
    }
}
