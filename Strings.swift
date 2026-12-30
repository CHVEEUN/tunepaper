import Foundation

/// Every text shown on screen. Korean and English share a line, so neither can go missing.
/// Web pages get it as window.S. Placeholders such as {n} are replaced with values.
enum Strings {
    static let table: [String: (ko: String, en: String)] = [
        "locale": ("ko-KR", "en-US"),
        // Events card
        "events": ("일정", "Events"), "today": ("오늘로", "Today"), "expand": ("크게 보기", "Expand"), "collapse": ("크게 보기 닫기", "Collapse"),
        "openCalendar": ("캘린더 열기", "Calendar"), "loading": ("일정 불러오는 중", "Loading events"),
        "calDenied": ("캘린더 접근 권한이 꺼져 있어요.", "Calendar access is off."), "openPrivacy": ("권한 설정 열기", "Open Settings"),
        "calAsk": ("캘린더 접근을 허용하면 일정이 나와요.", "Allow calendar access to see your events."),
        "until": ("{t}까지", "Until {t}"), "allDay": ("종일", "All day"), "ongoing": ("계속", "Ongoing"),
        "noEvents": ("일정이 없어요.", "No events."), "noEventsToday": ("오늘은 일정이 없어요.", "No events today."), "tomorrow": ("내일", "Tomorrow"),
        // To-do card
        "todo": ("할 일", "To-do"), "todoCount": ("할 일 {n}개", "To-do ({n})"), "clearDone": ("완료 지우기", "Clear done"), "addTodo": ("할 일 추가", "Add a to-do"),
        "done": ("완료", "Mark as done"), "undone": ("완료 취소", "Mark as not done"), "editHint": ("두 번 눌러 수정", "Double-click to edit"), "delete": ("삭제", "Delete"),
        // GitHub card
        "prs": ("GitHub PR", "Pull requests"), "prReview": ("리뷰 요청", "Review requests"), "prMine": ("내 PR", "Created by you"), "refresh": ("새로 고침", "Refresh"),
        "openGitHub": ("GitHub 열기", "GitHub"), "prStale": ("새로 고치지 못했어요.", "Couldn't refresh."), "prError": ("GitHub에 연결하지 못했어요.", "Couldn't reach GitHub."),
        "ghMissing": ("GitHub CLI(gh)를 설치하고 로그인하면 PR이 나와요.", "Install GitHub CLI (gh) and sign in to see your pull requests."), "ghInstall": ("설치 방법 보기", "How to install"),
        "ghLogin": ("터미널에서 gh auth login으로 로그인하면 PR이 나와요.", "Run gh auth login in Terminal to see your pull requests."),
        "prDraft": ("초안", "Draft"), "prConflict": ("충돌", "Conflicts"), "prChanges": ("변경 요청", "Needs changes"), "prApproved": ("승인됨", "Approved"), "prWaiting": ("리뷰 대기", "Needs review"),
        "ciOK": ("검사 통과", "Checks passed"), "ciFail": ("검사 실패", "Checks failed"), "ciRun": ("검사 중", "Checks running"), "ciNone": ("검사 없음", "No checks"),
        "ciFailShort": ("검사 실패", "Failing"), "ciRunShort": ("검사 중", "Running"),
        // Calendar
        "month": ("월간", "Month"), "week": ("주간", "Week"), "calToday": ("오늘", "Today"), "prev": ("이전", "Previous"), "next": ("다음", "Next"), "close": ("닫기", "Close"),
        "noEventsThisWeek": ("이번 주는 일정이 없어요.", "No events this week."), "noEventsWeek": ("이 주에는 일정이 없어요.", "No events in this week."),
        "more": ("+{n}개", "+{n} more"), "count": ("{n}개", "{n} events"), "dayHint": ("하루 일정 보기", "Show this day"), "dayEvents": ("{d}, 일정 {n}개", "{d}, events: {n}"),
        // Playback
        "pause": ("일시정지", "Pause"), "play": ("재생", "Play"), "prevTrack": ("이전 곡", "Previous track"), "nextTrack": ("다음 곡", "Next track"), "shuffle": ("셔플", "Shuffle"),
        "spotifyDenied": ("스포티파이 제어 권한이 꺼져 있어요.", "Spotify access is off."), "spotifyMissing": ("스포티파이 앱을 설치하면 음악이 나와요.", "Install Spotify to play music."),
        "volume": ("음량", "Volume"), "macVolume": ("Mac 전체 음량", "Mac volume"), "volumeHint": ("위아래로 끌어 음량 조절", "Drag up or down to change the volume"),
        "volumeFixed": ("이 스피커는 여기서 음량을 바꿀 수 없어요.", "This speaker's volume can't be changed here."), "volumeFailed": ("스포티파이 음량을 읽지 못했어요.", "Couldn't read Spotify's volume."),
        "getSpotify": ("설치 페이지 열기", "Get Spotify"),
        // Playlists
        "lists": ("재생목록", "Playlists"), "listOne": ("재생목록", "Playlist"), "listAlbum": ("앨범", "Album"), "listArtist": ("아티스트", "Artist"), "listPage": ("{n} 페이지", "{n} page"),
        "listPaste": ("재생목록, 앨범, 아티스트 링크 붙여 넣기", "Paste a playlist, album or artist link"), "listName": ("이름", "Name"), "listDone": ("완료", "Done"),
        "listLooking": ("이름을 불러오는 중", "Looking up the name"), "listNamed": ("이름을 확인하고 Enter를 누르세요.", "Check the name and press Enter."),
        "listUp": ("위로", "Move up"), "listDown": ("아래로", "Move down"), "listTwice": ("이미 목록에 있어요.", "This is already in the list."),
        "listBadLink": ("Spotify나 YouTube의 재생목록, 앨범, 아티스트 링크만 넣을 수 있어요.", "Only Spotify and YouTube links to playlists, albums or artists work here."),
        "listStarting": ("트는 중", "Starting"),
        // Settings menu
        "display": ("표시할 모니터", "Display"), "mainDisplay": ("주 화면", "Main display"), "notConnected": ("연결 안 됨", "not connected"),
        "app": ("Tunepaper", "Tunepaper"), "settings": ("설정", "Settings"), "background": ("배경", "Background"), "bgCover": ("재생 중인 앨범 커버", "Album cover"),
        "bgSky": ("시간에 따라 바뀌는 하늘", "Sky that follows the time"), "bgOwn": ("내 기존 배경화면 유지", "Keep my wallpaper"),
        "position": ("위치", "Position"), "left": ("왼쪽", "Left"), "right": ("오른쪽", "Right"), "bigCalendar": ("캘린더 크게 보기", "Large calendar"), "lyrics": ("가사 보기", "Lyrics"),
        "cards": ("카드 표시", "Cards"), "calendars": ("표시할 캘린더", "Calendars"), "login": ("로그인할 때 자동 실행", "Open at login"), "quit": ("끝내기", "Quit"),
        "edit": ("편집", "Edit"), "undo": ("실행 취소", "Undo"), "cut": ("오려두기", "Cut"), "copy": ("복사", "Copy"), "paste": ("붙여넣기", "Paste"), "selectAll": ("전체 선택", "Select All"),
        "untitled": ("제목 없음", "Untitled"),
    ]
    /// Korean if the Mac or this app is set to Korean, English otherwise.
    static var korean = Bundle.main.preferredLocalizations.first?.hasPrefix("ko") ?? false
    static func script() -> String {
        var d = table.mapValues { korean ? $0.ko : $0.en }
        d["lang"] = korean ? "ko" : "en"
        let j = String(decoding: try! JSONSerialization.data(withJSONObject: d), as: UTF8.self)
        return """
        window.S=\(j);window.fill=(s,v)=>s.replace(/\\{(\\w)\\}/g,(_,k)=>v[k]);document.documentElement&&(document.documentElement.lang=S.lang);
        addEventListener('DOMContentLoaded',()=>{document.documentElement.lang=S.lang});
        """
    }
}
func S(_ key: String) -> String {
    guard let s = Strings.table[key] else { assertionFailure(key); return key }
    return Strings.korean ? s.ko : s.en
}
