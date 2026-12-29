//! Saved playlists, albums and artists. A port of Playlist in ../../Playlists.swift.
//! Only the ID is kept from a link, and every address is built again from it.
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Spotify,
    Youtube,
    Music, // YouTube Music
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Playlist,
    Album,
    Artist, // on YouTube a channel, by ID or @handle
}
const SERVICES: [(Service, &str); 3] = [(Service::Spotify, "spotify"), (Service::Youtube, "youtube"), (Service::Music, "music")];
const KINDS: [(Kind, &str); 3] = [(Kind::Playlist, "playlist"), (Kind::Album, "album"), (Kind::Artist, "artist")];

#[derive(Clone, Debug, PartialEq)]
pub struct Playlist {
    pub service: Service,
    pub kind: Kind,
    pub code: String,
    pub name: String,
}
impl Playlist {
    fn new(service: Service, kind: &str, code: &str, name: &str) -> Option<Playlist> {
        let kind = KINDS.iter().find(|k| k.1 == kind)?.0;
        valid(code, service, kind).then(|| Playlist { service, kind, code: code.into(), name: clean(name) })
    }
    fn words(&self) -> (&'static str, &'static str) {
        (SERVICES.iter().find(|s| s.0 == self.service).unwrap().1, KINDS.iter().find(|k| k.0 == self.kind).unwrap().1)
    }
    pub fn id(&self) -> String {
        let (s, k) = self.words();
        format!("{s}:{k}:{}", self.code)
    }
    /// YouTube has no address that starts an artist's songs, so this only opens the page.
    fn page(&self) -> bool {
        self.service != Service::Spotify && self.kind == Kind::Artist
    }
    /// Opens it: in the Spotify app, or in the browser at the first song.
    pub fn url(&self) -> String {
        if self.service == Service::Spotify { return self.id() }
        let path = match self.kind {
            Kind::Artist if self.code.starts_with('@') => self.code.clone(),
            Kind::Artist => format!("channel/{}", self.code),
            _ => format!("watch?list={}", self.code),
        };
        format!("https://{}.youtube.com/{path}", if self.service == Service::Music { "music" } else { "www" })
    }
    /// The services' public name lookup. It needs no sign-in. YouTube has none for channels.
    pub fn lookup(&self) -> Option<String> {
        match self.service {
            Service::Spotify => Some(format!("https://open.spotify.com/oembed?url=https://open.spotify.com/{}/{}", self.words().1, self.code)),
            _ if self.page() => None,
            _ => Some(format!("https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/playlist?list%3D{}", self.code)),
        }
    }
    /// The key of the text used when no name is found.
    pub fn plain_name(&self) -> &'static str {
        match self.kind { Kind::Playlist => "listOne", Kind::Album => "listAlbum", Kind::Artist => "listArtist" }
    }
    pub fn json(&self) -> Value {
        json!({"id": self.id(), "service": self.words().0, "name": self.name, "page": self.page()})
    }
    pub fn from_json(v: &Value) -> Option<Playlist> {
        let p: Vec<&str> = v["id"].as_str()?.split(':').collect();
        let [s, k, code] = p[..] else { return None };
        Playlist::new(SERVICES.iter().find(|x| x.1 == s)?.0, k, code, v["name"].as_str()?)
    }
    pub fn from_link(link: &str) -> Option<Playlist> {
        let text = link.trim();
        if let Some(r) = text.strip_prefix("spotify:") {
            let (kind, code) = r.split_once(':')?;
            return Playlist::new(Service::Spotify, kind, code, "");
        }
        let (scheme, rest) = text.split_once("://").unwrap_or(("https", text));
        if !["https", "http"].contains(&scheme.to_ascii_lowercase().as_str()) { return None }
        let rest = rest.split('#').next()?;
        let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = place.split_once('/').unwrap_or((place, ""));
        let mut p: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let service = match host.to_ascii_lowercase().as_str() {
            "open.spotify.com" => Service::Spotify,
            "music.youtube.com" => Service::Music,
            "youtube.com" | "www.youtube.com" | "m.youtube.com" => Service::Youtube,
            _ => return None,
        };
        if service == Service::Spotify {
            if p.first().is_some_and(|f| f.starts_with("intl-")) { p.remove(0); }
            let [kind, code] = p[..] else { return None };
            return Playlist::new(service, kind, code, "");
        }
        match p[..] {
            ["channel", code, ..] => Playlist::new(service, "artist", code, ""),
            [handle, ..] if handle.starts_with('@') => Playlist::new(service, "artist", handle, ""),
            _ => Playlist::new(service, "playlist", query.split('&').find_map(|q| q.strip_prefix("list="))?, ""),
        }
    }
}
fn valid(s: &str, service: Service, kind: Kind) -> bool {
    let plain = |s: &str, also: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || also.as_bytes().contains(&b));
    match (service, kind) {
        (Service::Spotify, _) => s.len() == 22 && plain(s, ""),
        (_, Kind::Playlist) => (2..=100).contains(&s.len()) && plain(s, "-_"),
        (_, Kind::Album) => false,
        (_, Kind::Artist) => match s.strip_prefix('@') {
            Some(r) => (4..=31).contains(&s.len()) && plain(r, "-_."),
            None => s.starts_with("UC") && s.len() == 24 && plain(s, "-_"),
        },
    }
}
pub fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().chars().take(100).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_links_and_drops_the_tracking_part() {
        let id = "37i9dQZF1DXcBWIGoYBM5M";
        for (link, want) in [
            (format!(" https://open.spotify.com/playlist/{id}?si=abc&pt=1 "), format!("spotify:playlist:{id}")),
            (format!("open.spotify.com/intl-ko/album/{id}#x"), format!("spotify:album:{id}")),
            (format!("spotify:artist:{id}"), format!("spotify:artist:{id}")),
            ("https://www.youtube.com/watch?v=abc&list=PL_x-1&index=2".into(), "youtube:playlist:PL_x-1".into()),
            ("https://music.youtube.com/playlist?list=OLAK5uy_k&si=1".into(), "music:playlist:OLAK5uy_k".into()),
            ("https://www.youtube.com/@some.one/videos".into(), "youtube:artist:@some.one".into()),
            ("https://music.youtube.com/channel/UC0123456789012345678901".into(), "music:artist:UC0123456789012345678901".into()),
        ] {
            let p = Playlist::from_link(&link).unwrap_or_else(|| panic!("{link}"));
            assert_eq!(p.id(), want);
            assert_eq!(Playlist::from_json(&p.json()), Some(p));
        }
    }
    #[test]
    fn refuses_everything_else() {
        let id = "37i9dQZF1DXcBWIGoYBM5M";
        for link in ["", "hello", "https://open.spotify.com/track/37i9dQZF1DXcBWIGoYBM5M", "https://evil.example/playlist?list=PL12", "file:///c:/x", "https://www.youtube.com/watch?v=abc",
            "https://open.spotify.com.evil.example/playlist/37i9dQZF1DXcBWIGoYBM5M", "https://a@www.youtube.com/playlist?list=PL12", "spotify:playlist:short", "https://www.youtube.com/playlist?list=PL%2212"] {
            assert_eq!(Playlist::from_link(link), None, "{link}");
        }
        assert_eq!(Playlist::from_link(&format!("spotify:playlist:{id}:play")), None);
    }
    #[test]
    fn builds_addresses() {
        let at = |l: &str| Playlist::from_link(l).unwrap();
        assert_eq!(at("youtube.com/playlist?list=PL12").url(), "https://www.youtube.com/watch?list=PL12");
        assert_eq!(at("music.youtube.com/channel/UC0123456789012345678901").url(), "https://music.youtube.com/channel/UC0123456789012345678901");
        assert!(at("youtube.com/@abc").lookup().is_none() && at("youtube.com/@abc").json()["page"] == true);
        assert_eq!(clean(" a\nb "), "a b");
    }
}
