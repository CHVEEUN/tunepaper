//! The pages are shared with the Mac version and built into the program. Only the font and its permission differ.
pub const PAGES: &[(&str, &str)] = &[
    ("background", include_str!("../../background.html")),
    ("stage", include_str!("../../stage.html")),
    ("controls", include_str!("../../controls.html")),
    ("panel", include_str!("../../panel.html")),
    ("calendar", include_str!("../../calendar.html")),
    ("lists", include_str!("../../lists.html")),
    ("gear", include_str!("gear.html")),
    ("feeds", include_str!("feeds.html")),
];
pub const ORIGIN: &str = "https://tunepaper.localhost/";

fn page(name: &str) -> Option<String> {
    let p = PAGES.iter().find(|p| p.0 == name)?.1;
    // Apple's font is only on Apple devices. Pretendard has the same shapes for Korean and thin weights for the weekday.
    Some(p.replace("default-src 'none';", "default-src 'none'; font-src 'self';").replace("; font-src file:", "")
        .replacen("<style>", "<style>\n@font-face{font-family:Pretendard;src:url(Pretendard.woff2);font-weight:45 920}", 1)
        .replace("\"Apple SD Gothic Neo\",-apple-system,", "Pretendard,\"Segoe UI\",\"Malgun Gothic\",")
        // In the page itself: on Windows a start-up script can run before the page has an element to colour.
        .replacen("<script>", &format!("<script>{}</script>\n<script>", look_script()), 1))
}
/// Changes the text and card colours together with the background. The Mac app keeps this script in Look.swift.
fn look_script() -> &'static str {
    include_str!("../../Look.swift").split_once("static let script = \"\"\"").and_then(|s| s.1.split_once("\"\"\"")).map_or("", |s| s.0)
}
/// Content and type for an address under ORIGIN.
pub fn load(path: &str) -> Option<(Vec<u8>, &'static str)> {
    match path {
        "Ballet.ttf" => Some((include_bytes!("../../fonts/Ballet.ttf").to_vec(), "font/ttf")),
        "Pretendard.woff2" => Some((include_bytes!("../assets/Pretendard.woff2").to_vec(), "font/woff2")),
        _ => Some((page(path.strip_suffix(".html")?)?.into_bytes(), "text/html; charset=utf-8")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Fails if a change to the shared pages breaks the replacements above.
    #[test]
    fn every_page_gets_the_font_and_the_bridge() {
        for (n, src) in PAGES {
            let p = page(n).unwrap();
            assert!(p.matches("font-src").count() == 1 && p.contains("font-src 'self'") && !p.contains("file:"), "{n}");
            assert!(p.contains("messageHandlers"), "{n}");
            assert!(p.contains("const look=(()=>{") && p.contains("timer=setTimeout(put,1000)}})();"), "{n}");
            assert!(src.matches("font:").count() == 0 || *n == "background" || p.contains("Pretendard,\"Segoe UI\""), "{n}");
        }
    }
}
