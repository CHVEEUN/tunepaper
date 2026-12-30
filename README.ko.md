# Tunepaper

[English](README.md)

지금 듣는 음악, 오늘 일정, 할 일, GitHub PR을 흐린 앨범 커버 위에 보여 주는 Mac 바탕화면입니다.

![예시 데이터로 만든 Tunepaper 화면](docs/desktop.jpg)

![예시 데이터로 만든 월간 달력](docs/calendar.jpg)

[Windows 버전](windows/README.ko.md)도 있습니다.

## 기능

- **음악:** 이 Mac의 Spotify 앱을 보여 주고 제어합니다. Spotify가 재생 중이 아니면 브라우저의 유튜브나 유튜브 뮤직처럼 macOS "지금 재생 중"에 나오는 앱을 보여 줍니다. 일반 영상도 나옵니다.
- **음량:** 커버 옆 레코드판을 위아래로 끌어 조절합니다. Spotify는 Spotify 음량만, 다른 앱은 Mac 전체 음량이 바뀝니다.
- **재생목록:** Spotify나 유튜브의 재생목록, 앨범, 아티스트 링크를 붙여 넣고, 재생 버튼 옆 목록 버튼에서 고릅니다. Spotify는 앱에서 바로 재생하고, 유튜브는 브라우저에서 엽니다. 이때 재생 버튼을 직접 눌러야 할 수도 있습니다. 유튜브 아티스트와 채널은 페이지만 엽니다.
- **가사:** 처음에는 꺼져 있고 설정에서 켭니다. [LRCLIB](https://lrclib.net)에 시간이 맞춰진 가사가 있는 곡이면 재생 버튼 아래에 지금 줄과 다음 줄을 보여 줍니다. 일반 영상에는 나오지 않습니다.
- **일정:** 캘린더 앱에 등록된 모든 계정의 일정을 보여 줍니다. 읽기만 합니다. "크게 보기"를 누르면 월간·주간 달력이 열립니다.
- **할 일:** 바탕화면에서 바로 적고 체크합니다.
- **GitHub PR:** 리뷰 요청과 내가 연 PR을 5분마다 새로 읽습니다. 누르면 브라우저에서 열립니다.
- **배경:** 앨범 커버, 시간대에 따라 바뀌는 색, 지금 쓰는 배경화면 중에서 고릅니다. 노래가 바뀌면 모든 모니터에서 함께 천천히 바뀝니다. 밝은 커버에서는 글자가 어두운 색으로 바뀌어 잘 읽힙니다.
- **모니터:** 배경은 모든 모니터에 나옵니다. 시각, 음악, 카드를 보여 줄 모니터를 고를 수 있습니다. 그 모니터의 연결을 끊으면 다시 연결할 때까지 주 화면에 나옵니다.
- **언어:** Mac이 한국어면 한국어, 그 밖에는 영어입니다. 언어를 바꾼 뒤에는 앱을 다시 실행하세요.

배경, 위치, 표시할 모니터, 가사, 카드, 캘린더, 로그인 시 자동 실행은 시각 옆 톱니바퀴나 메뉴 막대의 해 아이콘에서 바꿉니다.

## 필요한 것

- macOS 14 이상
- Homebrew나 소스로 설치하려면 Xcode 명령어 도구 (`xcode-select --install`)
- GitHub PR 카드를 쓰려면 [GitHub CLI](https://cli.github.com)를 설치하고 `gh auth login`으로 로그인

## 설치

### 내려받아 설치

1. [Tunepaper-1.2.2.dmg](https://github.com/CHVEEUN/tunepaper/releases/download/v1.2.2/Tunepaper-1.2.2.dmg)를 내려받습니다.
2. Tunepaper가 켜져 있으면 메뉴에서 종료합니다.
3. 파일을 열어 Tunepaper를 Applications로 끌어다 놓고, 거기서 엽니다.

Apple 공증을 받은 앱이고, Apple Silicon과 Intel Mac에서 모두 됩니다. 업데이트할 때는 새 파일로 똑같이 하고 기존 앱을 대치하세요.

### Homebrew로 설치

```bash
brew install CHVEEUN/tap/tunepaper
```

Homebrew가 이 Mac에서 앱을 빌드합니다. Command Line Tools가 오래됐다고 나오면 시스템 설정 > 일반 > 소프트웨어 업데이트에서 먼저 업데이트하세요.

- **열기:** `tunepaper` 실행
- **업데이트:** 메뉴에서 앱을 종료하고 `brew update`와 `brew upgrade tunepaper`를 실행한 뒤 다시 열기
- **제거:** 메뉴에서 앱을 종료하고 `brew uninstall tunepaper` 실행

### 소스로 설치

소스를 내려받아 그 폴더에서 터미널을 열고 실행합니다.

```bash
bash build.sh
```

이 Mac에서 앱을 빌드해 `~/Applications/Tunepaper.app`에 넣고 실행합니다.

## 권한

처음 필요할 때 macOS가 묻습니다. 앱을 다시 빌드하면 또 물을 수 있습니다.

- **캘린더:** 일정을 보여 줄 때 씁니다. 일정을 바꾸지 않습니다.
- **Spotify 제어:** 재생 중인 곡을 읽고 재생, 일시정지, 곡 넘기기, 셔플, 음량 조절, 재생목록 재생을 할 때 씁니다.
- **브라우저 제어:** 유튜브 커버가 작을 때만 씁니다. 재생 중인 유튜브 탭을 찾아 선명한 커버를 보여 줍니다. 거부하면 작은 커버가 그대로 나옵니다. Chrome, Safari, Edge, Brave, Arc, Vivaldi에서 됩니다.

## 개인 정보

이 앱에는 계정, 사용 분석, 서버가 없습니다. 접속하는 곳은 다음뿐입니다.

- `i.scdn.co`: Spotify 앨범 커버
- `i.ytimg.com`: 유튜브 썸네일
- `open.spotify.com` 또는 `www.youtube.com`: 재생목록을 추가할 때 이름을 한 번 불러옵니다
- `lrclib.net`: 가사를 찾을 때 재생 중인 곡의 제목, 가수, 앨범, 길이를 보냅니다. 영상은 제목이 노래처럼 보일 때만 보냅니다. 가사를 끄면 아무것도 보내지 않습니다
- GitHub: `gh`를 통해 PR을 읽습니다. 앱은 GitHub 토큰을 읽거나 저장하지 않습니다.

브라우저 탭에서는 유튜브 영상의 주소와 제목만 가져오고 저장하지 않습니다. 할 일은 `~/Library/Application Support/Tunepaper/todos.json`에, 재생목록은 추적용 부분을 뺀 채 같은 폴더의 `playlists.json`에, 설정과 마지막 커버의 작은 사본은 이 Mac의 앱 환경설정에 저장합니다.

## 알려진 한계

다른 앱의 재생 정보를 읽는 Apple 공식 방법이 없어서 [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter)로 비공개 프레임워크를 씁니다. macOS 업데이트로 멈출 수 있습니다. Spotify 연동은 영향을 받지 않습니다.

## 제거

로그인 시 자동 실행을 켰다면 끄고, 메뉴에서 앱을 종료한 뒤 다음을 지웁니다.

- 내려받아 설치했다면 Applications의 `Tunepaper.app`, 소스로 설치했다면 `~/Applications/Tunepaper.app` (Homebrew로 설치했다면 대신 `brew uninstall tunepaper` 실행)
- `~/Library/Application Support/Tunepaper` (할 일과 재생목록이 들어 있습니다)

설정까지 지우려면 `defaults delete local.tunepaper`를 실행합니다.

## 라이선스

Tunepaper는 [MIT 라이선스](LICENSE)로 공개합니다. 다음을 포함합니다.

- [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter) v0.9.1 (커밋 `ca788dc4375c50433e64c7891a8002eda2018a3d`), [BSD 3-Clause](vendor/mediaremote-adapter/LICENSE)
- [Ballet](https://github.com/Omnibus-Type/Ballet) 폰트, Copyright 2020 The Ballet Project Authors, [SIL Open Font License 1.1](fonts/OFL.txt)

Tunepaper는 Spotify, YouTube, GitHub, Apple과 관련이 없습니다.
