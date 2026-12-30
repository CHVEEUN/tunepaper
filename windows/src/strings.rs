//! Every text shown on screen. Korean and English share a line, so neither can go missing.
//! The pages get it as window.S. Placeholders such as {n} are replaced with values. Shared texts match ../../Strings.swift.
use serde_json::{Map, Value};

#[rustfmt::skip]
pub const TABLE: &[(&str, &str, &str)] = &[
    ("locale", "ko-KR", "en-US"),
    ("events", "일정", "Events"),
    ("today", "오늘로", "Today"),
    ("expand", "크게 보기", "Expand"),
    ("collapse", "크게 보기 닫기", "Collapse"),
    ("openCalendar", "캘린더 열기", "Calendar"),
    ("loading", "일정 불러오는 중", "Loading events"),
    ("calDenied", "캘린더 주소를 넣으면 일정이 나와요.", "Add a calendar address to see your events."),
    ("openPrivacy", "주소 넣기", "Add address"),
    ("calAsk", "캘린더 주소를 넣으면 일정이 나와요.", "Add a calendar address to see your events."),
    ("until", "{t}까지", "Until {t}"),
    ("allDay", "종일", "All day"),
    ("ongoing", "계속", "Ongoing"),
    ("noEvents", "일정이 없어요.", "No events."),
    ("noEventsToday", "오늘은 일정이 없어요.", "No events today."),
    ("tomorrow", "내일", "Tomorrow"),
    ("todo", "할 일", "To-do"),
    ("todoCount", "할 일 {n}개", "To-do ({n})"),
    ("clearDone", "완료 지우기", "Clear done"),
    ("addTodo", "할 일 추가", "Add a to-do"),
    ("done", "완료", "Mark as done"),
    ("undone", "완료 취소", "Mark as not done"),
    ("editHint", "두 번 눌러 수정", "Double-click to edit"),
    ("edit", "편집", "Edit"),
    ("delete", "삭제", "Delete"),
    ("prs", "GitHub PR", "Pull requests"),
    ("prReview", "리뷰 요청", "Review requests"),
    ("prMine", "내 PR", "Created by you"),
    ("refresh", "새로 고침", "Refresh"),
    ("openGitHub", "GitHub 열기", "GitHub"),
    ("prStale", "새로 고치지 못했어요.", "Couldn't refresh."),
    ("prError", "GitHub에 연결하지 못했어요.", "Couldn't reach GitHub."),
    ("ghMissing", "GitHub CLI(gh)를 설치하고 로그인하면 PR이 나와요.", "Install GitHub CLI (gh) and sign in to see your pull requests."),
    ("ghInstall", "설치 방법 보기", "How to install"),
    ("ghLogin", "터미널에서 gh auth login으로 로그인하면 PR이 나와요.", "Run gh auth login in Terminal to see your pull requests."),
    ("prDraft", "초안", "Draft"),
    ("prConflict", "충돌", "Conflicts"),
    ("prChanges", "변경 요청", "Needs changes"),
    ("prApproved", "승인됨", "Approved"),
    ("prWaiting", "리뷰 대기", "Needs review"),
    ("ciOK", "검사 통과", "Checks passed"),
    ("ciFail", "검사 실패", "Checks failed"),
    ("ciRun", "검사 중", "Checks running"),
    ("ciNone", "검사 없음", "No checks"),
    ("ciFailShort", "검사 실패", "Failing"),
    ("ciRunShort", "검사 중", "Running"),
    ("month", "월간", "Month"),
    ("week", "주간", "Week"),
    ("calToday", "오늘", "Today"),
    ("prev", "이전", "Previous"),
    ("next", "다음", "Next"),
    ("close", "닫기", "Close"),
    ("noEventsThisWeek", "이번 주는 일정이 없어요.", "No events this week."),
    ("noEventsWeek", "이 주에는 일정이 없어요.", "No events in this week."),
    ("more", "+{n}개", "+{n} more"),
    ("count", "{n}개", "{n} events"),
    ("dayHint", "하루 일정 보기", "Show this day"),
    ("dayEvents", "{d}, 일정 {n}개", "{d}, events: {n}"),
    ("pause", "일시정지", "Pause"),
    ("play", "재생", "Play"),
    ("prevTrack", "이전 곡", "Previous track"),
    ("nextTrack", "다음 곡", "Next track"),
    ("shuffle", "셔플", "Shuffle"),
    ("spotifyMissing", "스포티파이 앱을 설치하면 음악이 나와요.", "Install Spotify to play music."),
    ("getSpotify", "설치 페이지 열기", "Get Spotify"),
    ("pcVolume", "PC 전체 음량", "PC volume"),
    ("volumeNone", "소리를 낼 스피커를 찾지 못했어요.", "No speaker was found."),
    ("volumeFailed", "스포티파이에서 음악을 틀면 음량을 바꿀 수 있어요.", "Play something in Spotify to change its volume."),
    ("lists", "재생목록", "Playlists"),
    ("listOne", "재생목록", "Playlist"),
    ("listAlbum", "앨범", "Album"),
    ("listArtist", "아티스트", "Artist"),
    ("listPage", "{n} 페이지", "{n} page"),
    ("listPaste", "재생목록, 앨범, 아티스트 링크 붙여 넣기", "Paste a playlist, album or artist link"),
    ("listName", "이름", "Name"),
    ("listDone", "완료", "Done"),
    ("listLooking", "이름을 불러오는 중", "Looking up the name"),
    ("listNamed", "이름을 확인하고 Enter를 누르세요.", "Check the name and press Enter."),
    ("listUp", "위로", "Move up"),
    ("listDown", "아래로", "Move down"),
    ("listTwice", "이미 목록에 있어요.", "This is already in the list."),
    ("listBadLink", "Spotify나 YouTube의 재생목록, 앨범, 아티스트 링크만 넣을 수 있어요.", "Only Spotify and YouTube links to playlists, albums or artists work here."),
    ("listStarting", "트는 중", "Starting"),
    ("lyrics", "가사 보기", "Lyrics"),
    ("app", "Tunepaper", "Tunepaper"),
    ("settings", "설정", "Settings"),
    ("background", "배경", "Background"),
    ("bgCover", "재생 중인 앨범 커버", "Album cover"),
    ("bgSky", "시간에 따라 바뀌는 하늘", "Sky that follows the time"),
    ("bgOwn", "내 기존 배경화면 유지", "Keep my wallpaper"),
    ("position", "위치", "Position"),
    ("left", "왼쪽", "Left"),
    ("right", "오른쪽", "Right"),
    ("bigCalendar", "캘린더 크게 보기", "Large calendar"),
    ("cards", "카드 표시", "Cards"),
    ("calendars", "표시할 캘린더", "Calendars"),
    ("login", "Windows 시작할 때 자동 실행", "Open at sign-in"),
    ("quit", "끝내기", "Quit"),
    ("untitled", "제목 없음", "Untitled"),
    ("monitor", "표시할 모니터", "Display"),
    ("monitorMain", "주 화면", "Main display"),
    ("calendarSetup", "캘린더 주소 관리...", "Calendar addresses..."),
    ("noWebView", "화면을 그리는 데 필요한 Microsoft Edge WebView2를 찾지 못했어요. 설치 페이지를 열까요?", "Tunepaper needs Microsoft Edge WebView2 to draw its views. Open the download page?"),
    ("noDesktop", "Windows 바탕화면을 찾지 못해 시작하지 못했어요.", "Couldn't start because the Windows desktop was not found."),
    ("feedsTitle", "캘린더 주소", "Calendar addresses"),
    ("feedsIntro", "캘린더의 iCal 주소를 넣으면 일정이 바탕화면에 나와요. 일정은 보기만 해요.", "Paste a calendar's iCal address to show its events on your desktop. Tunepaper only reads them."),
    ("feedsWhere", "주소 찾는 곳", "Where to find the address"),
    ("feedsGoogle", "구글: 컴퓨터에서 캘린더 설정을 열고 캘린더를 고른 뒤, 캘린더 통합의 iCal 형식 비공개 주소를 복사하세요.", "Google: on a computer, open Calendar settings, choose the calendar, then copy the secret address in iCal format under Integrate calendar."),
    ("feedsOutlook", "Outlook: 웹의 설정에서 공유 캘린더를 열어 캘린더를 게시하고 ICS 링크를 복사하세요.", "Outlook: on the web, open Shared calendars in settings, publish the calendar, then copy the ICS link."),
    ("feedsApple", "iCloud: 캘린더를 공개로 공유하고 링크를 복사하세요. 링크를 아는 사람은 누구나 볼 수 있어요.", "iCloud: share the calendar publicly and copy the link. Anyone with the link can see it."),
    ("feedsSecret", "이 주소를 아는 사람은 일정을 볼 수 있으니 공유하지 마세요. 주소는 이 PC에 암호화해 저장해요.", "Anyone with this address can see your events, so don't share it. It is stored encrypted on this PC."),
    ("feedsAdd", "추가", "Add"),
    ("feedsChecking", "확인하는 중", "Checking"),
    ("feedsRemove", "지우기", "Remove"),
    ("feedsNone", "넣은 주소가 없어요.", "No addresses yet."),
    ("feedsBad", "https로 시작하는 캘린더 주소를 넣어 주세요.", "Enter a calendar address that starts with https."),
    ("feedsFail", "이 주소에서 일정을 읽지 못했어요. 주소를 다시 확인해 주세요.", "Couldn't read events from this address. Check it and try again."),
    ("feedsStale", "새로 고치지 못했어요.", "Couldn't refresh."),
    ("feedsDup", "이미 넣은 주소예요.", "This address is already added."),
    ("calendar", "캘린더", "Calendar"),
];

pub fn text(ko: bool, key: &str) -> &'static str {
    match TABLE.iter().find(|r| r.0 == key) {
        Some(r) => if ko { r.1 } else { r.2 },
        None => { debug_assert!(false, "{key}"); "" }
    }
}
/// Runs in each page before its own script. Also gives the pages the message bridge they use on the Mac.
pub fn script(ko: bool) -> String {
    let mut d: Map<String, Value> = TABLE.iter().map(|r| (r.0.into(), (if ko { r.1 } else { r.2 }).into())).collect();
    d.insert("lang".into(), (if ko { "ko" } else { "en" }).into());
    format!(
        r#"window.S={};window.fill=(s,v)=>s.replace(/\{{(\w)\}}/g,(_,k)=>v[k]);
window.webkit={{messageHandlers:{{deck:{{postMessage:m=>window.chrome.webview.postMessage(m)}}}}}};
window.chrome.webview.addEventListener('message',e=>window.deck?.update(e.data));
addEventListener('DOMContentLoaded',()=>{{const r=document.documentElement;r.lang=S.lang;
r.addEventListener('mouseenter',()=>r.classList.add('over'));r.addEventListener('mouseleave',()=>r.classList.remove('over'))}});"#,
        Value::Object(d)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_use_only_known_texts() {
        for (name, page) in crate::pages::PAGES {
            let mut rest = *page;
            while let Some(i) = rest.find("S.") {
                let before = rest[..i].chars().last().unwrap_or(' ');
                rest = &rest[i + 2..];
                let key: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                if before.is_alphanumeric() || key.is_empty() || ["lang", "spotifyDenied"].contains(&key.as_str()) { continue }
                assert!(TABLE.iter().any(|r| r.0 == key), "{name}: {key}");
            }
        }
    }
}
