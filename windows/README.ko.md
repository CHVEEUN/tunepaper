# Windows용 Tunepaper

[English](README.md)

[Tunepaper](../README.ko.md)의 Windows 버전입니다. 지금 듣는 음악, 일정, 할 일, GitHub PR을 흐린 앨범 커버 위에 보여 줍니다.

모니터가 하나인 Windows 11 PC 한 대에서 시험했습니다. 가사, 캘린더 주소 연결, 로그인 시 자동 실행, 여러 모니터는 아직 실제 PC에서 시험하지 못했으니 문제가 있으면 알려 주세요.

## Mac 버전과 다른 점

- **음량:** 레코드판을 끌면 Windows 볼륨 믹서에서 Spotify의 음량이 바뀝니다. 그래서 Spotify 안의 음량 막대는 함께 움직이지 않을 수 있습니다. 다른 앱은 PC 전체 음량이 바뀝니다.
- **재생목록:** Windows에는 다른 프로그램이 Spotify 재생목록을 바로 트는 공식 방법이 없어서, 재생목록을 연 뒤 Windows 접근성 기능으로 그 화면의 재생 버튼을 눌러 줍니다. Spotify 창이 닫혀 있거나 최소화돼 있었다면 창이 올라오지 않습니다. Spotify 언어가 한국어나 영어일 때 됩니다. 재생목록이 열리기만 하면 Spotify에서 재생을 눌러 주세요.

## 필요한 것

- 64비트 Windows 10 또는 11과 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/consumer/) (Windows 11에는 들어 있습니다)
- GitHub PR 카드를 쓰려면 [GitHub CLI](https://cli.github.com)를 설치하고 `gh auth login`으로 로그인

## 설치

1. [릴리스 페이지](https://github.com/CHVEEUN/tunepaper/releases)에서 `Tunepaper-windows.zip`을 받아 계속 둘 폴더에 압축을 풉니다.
2. `Tunepaper.exe`를 엽니다. `WebView2Loader.dll`은 같은 폴더에 두세요.

서명하지 않은 프로그램이라 "Windows의 PC 보호" 화면이 나올 수 있습니다. 릴리스 설명에 있는 체크섬과 파일을 비교하거나, [직접 빌드](README.md#build)할 수 있습니다.

설정은 시각 옆 톱니바퀴나 작업 표시줄 구석의 아이콘에서 바꿉니다. 업데이트할 때는 그 메뉴에서 앱을 종료하고 파일을 바꾸세요.

## Mac 버전과 다른 점

- **음악:** Spotify와 다른 앱 모두 Windows 미디어 컨트롤에서 읽습니다.
- **일정:** 캘린더의 iCal 주소를 붙여 넣습니다. 구글, Outlook, iCloud와 `https` 캘린더 파일을 읽을 수 있습니다. 일정을 바꾸지 않으며, 주소는 이 PC에 암호화해 저장합니다.
- **위치:** 카드는 오른쪽에 나옵니다. 카드 쪽에 바탕화면 아이콘이 있으면 카드가 안쪽으로 비켜납니다.

## 개인 정보

이 앱에는 계정, 사용 분석, 서버가 없습니다. 앱이 직접 접속하는 곳은 추가한 캘린더 주소, 재생목록을 추가할 때 이름을 한 번 불러오는 `open.spotify.com` 또는 `www.youtube.com`, 가사를 찾는 `lrclib.net`, `gh`를 통한 GitHub뿐입니다. 가사는 처음에 꺼져 있습니다. 켜 두면 가사를 찾기 위해 재생 중인 곡의 제목, 가수, 앨범, 길이를 보냅니다. 영상이나 다른 앱은 제목이 노래처럼 보일 때만 보냅니다. GitHub 토큰은 읽거나 저장하지 않습니다. 화면은 Microsoft의 WebView2 Runtime이 그리며, 여기에는 [별도의 개인 정보 안내](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy)가 적용됩니다.

## 제거

로그인 시 자동 실행을 켰다면 끄고, 메뉴에서 앱을 종료한 뒤 프로그램 폴더와 다음 폴더를 지웁니다.

- `%APPDATA%\Tunepaper` (할 일, 재생목록, 설정, 캘린더 주소가 들어 있습니다)
- `%LOCALAPPDATA%\Tunepaper`
