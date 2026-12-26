use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(rename = "artistId")]
    pub artist_id: Option<String>,
    pub album: Option<String>,
    #[serde(rename = "albumId")]
    pub album_id: Option<String>,
    pub cover: String,
    /// Seconds; zero when unknown.
    pub dur: u32,
    /// True for music videos and uploads rather than catalogue audio.
    pub video: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Item {
    Track(Track),
    Album(Link),
    Artist(Link),
    Playlist(Link),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub title: String,
    pub sub: String,
    pub cover: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Section {
    pub title: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Page {
    pub title: String,
    pub sub: String,
    pub about: String,
    pub cover: String,
    pub sections: Vec<Section>,
}

impl Page {
    pub fn tracks(&self) -> Vec<Track> {
        self.sections.iter().flat_map(|s| &s.items)
            .filter_map(|i| if let Item::Track(t) = i { Some(t.clone()) } else { None })
            .collect()
    }
}
