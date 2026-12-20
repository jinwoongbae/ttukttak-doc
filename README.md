> **이 저장소는 보관되었습니다.** 뚝딱문서는 이제 [jinwoongbae/ttukttak](https://github.com/jinwoongbae/ttukttak/tree/main/apps/doc)의 `apps/doc`에서 개발합니다.
> 지금까지의 커밋 기록은 모두 그쪽으로 옮겨 갔습니다. 예전 릴리스는 이 저장소에 그대로 있고, 새 릴리스는 새 저장소에 `doc-v…` 태그로 올라갑니다.

# 뚝딱문서 (TtukttakDoc)

무료 문서 편집기. 한글(hwp·hwpx)과 워드(docx) 문서를 열고, 고치고, 다시 저장합니다. Rust + egui.

목표: 남이 보낸 한글·워드 문서를 돈 들이지 않고 열어 보고, 고쳐서 돌려보낼 수 있는 프로그램.

## 실행

```
cargo run --release -- [문서.hwpx]
```

## 기능

- **열기:** hwpx(한글 2010 이후의 XML 문서), hwp(한글 5.0 이후의 기본 형식), docx(워드). 파일을 창에 끌어다 놓아도 열립니다.
- **보기:** 쪽 나누기, 글꼴·크기·진하게·기울임·밑줄·취소선·글자 색·형광펜, 위·아래 첨자, 장평·자간, 문단 정렬·들여쓰기·문단 간격·줄 간격(한글식 % 와 워드식 배수·고정·최소 모두), 표(칸 합치기, 테두리, 배경색, 세로 정렬), 그림, 글상자, 머리말·꼬리말, 쪽 번호. 아직 그대로 보여주지 못하는 것(수식, 도형, 차트 등)은 자리만 표시하고 상태 표시줄에 알려 줍니다.
- **편집:** 글자 입력(한글 입력기 조합 중인 글자도 바로 보임), 지우기, 문단 나누기·합치기(Enter·Backspace), 줄 바꿈(Shift+Enter), 탭, 마우스로 위치 지정·끌어서 선택·더블클릭으로 낱말 선택, 방향키·Home·End·Ctrl+Home/End(Shift로 선택), 모두 선택, 잘라내기·복사·붙여넣기, 되돌리기·다시 하기, 글자 모양(글꼴·크기·진하게·기울임·밑줄·취소선·색), 문단 정렬, 찾기·바꾸기(Ctrl+F·Ctrl+H, 모두 바꾸기), 표 만들기·줄과 칸 넣기·지우기, 확대·축소
- **저장:** hwpx, docx. PDF로 저장, 인쇄(PDF로 만들어 열어 줌). 명령줄에서는 Markdown(.md)으로 쓴 글을 hwpx·docx·pdf 문서로 만들 수 있음
  - docx로 저장할 때, 문서가 쓰는 글꼴 중 Windows에 원래 없는 것(함께 설치되는 글꼴, 직접 넣은 글꼴)은 문서에 쓴 글자만 골라 파일 안에 넣습니다. 받는 사람의 워드에 그 글꼴이 없어도 같은 모양으로 보입니다. 글꼴 만든 곳이 넣기를 막은 글꼴과 PostScript 방식 글꼴(.otf, 예: Noto Sans KR)은 넣지 않습니다.
  - hwpx로 저장할 때 한컴오피스에 없는 글꼴(함께 설치되는 글꼴, 직접 넣은 글꼴)을 쓰고 있으면 알려 줍니다. 한글 문서는 글꼴을 담아 보낼 수 없어 받는 쪽 한글에서는 다른 글꼴로 바뀝니다. docx에 넣지 못한 글꼴도 같은 식으로 알려 줍니다. 같은 파일에서 같은 글꼴은 한 번만 창으로 묻고, 그 뒤로는 상태 표시줄에 적습니다.

### 단축키

| 키 | 하는 일 |
|---|---|
| Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S | 새 문서 / 열기 / 저장 / 다른 이름으로 저장 |
| Ctrl+P | 인쇄 |
| Ctrl+Z / Ctrl+Y | 되돌리기 / 다시 하기 |
| Ctrl+B / Ctrl+I / Ctrl+U | 진하게 / 기울임 / 밑줄 |
| Ctrl+F, Ctrl+H | 찾기·바꾸기 |
| Ctrl+A | 모두 선택 |
| Ctrl++ / Ctrl+- | 확대 / 축소 |

### 글꼴

문서가 쓰는 글꼴을 다음 순서로 찾습니다.

1. 프로그램 폴더의 `fonts` (함께 설치되는 무료 글꼴)
2. Windows 글꼴 폴더와 사용자 글꼴 폴더
3. `%APPDATA%\ttukttak-doc\fonts` (직접 넣는 글꼴)

PC에 없는 글꼴은 비슷한 글꼴로 대신합니다. 함초롬바탕·한컴바탕·신명조 → 나눔명조(없으면 바탕), 함초롬돋움·한컴돋움·중고딕 → 나눔고딕(없으면 맑은 고딕), Calibri → Carlito, Cambria → Caladea, Times New Roman → Tinos처럼 글자 폭이 같은 글꼴로 바꿔 줄이 같은 곳에서 나뉘게 합니다.

함께 설치되는 글꼴(모두 SIL Open Font License 1.1): 나눔고딕, 나눔명조, 나눔고딕코딩, 나눔손글씨 펜, Noto Sans KR, Noto Serif KR, 고운바탕, 고운돋움, IBM Plex Sans KR, 검은고딕(Black Han Sans), 도현, Carlito, Caladea, Tinos, Cousine. 목록과 받는 곳은 `scripts/fonts.txt`, 라이선스는 설치 폴더의 `fonts\licenses`에 있습니다. 저장소에는 넣지 않고 `scripts\fetch_fonts.ps1`이 받아서 해시로 확인합니다.

### 한자 변환

한자 키나 F9(또는 툴바의 "한자")를 누르면 한자 창이 뜨고, 후보마다 뜻(훈음)이 함께 나옵니다. 숫자 1–9, 클릭, ↑↓와 Enter로 고르고 ←→로 쪽을 넘깁니다.

- 커서 바로 앞이 사전에 있는 낱말이면 낱말째 바꿉니다(대학 → 大學). "한 글자씩"(Space)을 누르면 글자마다 바꿉니다.
- 글자를 끌어서 고르고 누르면, 고른 것이 낱말이면 통째로, 아니면 앞 글자부터 하나씩 바꿉니다.
- 한자에서 누르면 한글로 돌아갑니다.
- 영어 낱말에서 누르면 한국어 낱말 후보가 뜨고(school → 학교), 고르면 이어서 한자 후보가 뜹니다(學校).
- 한/영을 잘못 놓고 친 글자도 후보로 나옵니다(eogkr → 대학).

### 번역

툴바의 "번역"(Ctrl+Shift+T)으로 고른 부분이나 문서 전체를 12개 언어로 번역합니다. 문서 전체를 맥락으로 함께 보내 이름·용어·말투를 맞추고, 문단마다 번역해 서식과 표는 그대로 둡니다. 원문과 번역을 나란히 보여 준 뒤 "바꾸기", "아래에 넣기", "새 문서로" 중에 고릅니다.

번역 서비스는 골라 쓰고, 키는 쓰는 사람이 서비스마다 넣습니다(Windows DPAPI로 암호화해 이 PC의 이 사용자만 풀 수 있게 저장). 키가 없으면 창에 서비스별 "키 받기" 안내가 나오고, 키 받는 페이지에서 키를 **복사하기만 하면** 뚝딱문서가 알아보고 넣습니다(키를 기다리는 동안만 클립보드를 봅니다. 복사한 키가 다른 서비스 것이면 그 서비스로 바꿉니다).

| 서비스 | 비용 | 기본 모델 |
|---|---|---|
| Google Gemini | [무료 키](https://aistudio.google.com/apikey) 있음 | `gemini-flash-latest` (없어지면 쓸 수 있는 최신 Flash) |
| DeepL | 한 달 50만 자 무료(Free 키) | — (요청 문구는 받지 않음) |
| Claude (Anthropic) | 유료 | `claude-opus-5-5` |
| ChatGPT (OpenAI) | 유료 | `gpt-5-mini` |
| 직접 지정 | OpenAI 방식 서버(Ollama, LM Studio 등) | 직접 넣음 |

모델 이름은 창에서 바꿀 수 있습니다. 번역할 글과 문서 내용은 고른 서비스로 보내집니다(직접 지정한 내 PC의 서버면 밖으로 나가지 않음).

### 한/영 고침

F8(또는 툴바의 "한/영")을 누르면 커서 앞 낱말이나 고른 글자를 반대 자판으로 고칩니다(eogkr ↔ 대학, ㅗ디ㅣㅐ ↔ hello). 두벌식 자판 기준입니다.

자료는 libhangul의 한자 사전(BSD-3-Clause)과 Unicode의 Unihan에서 만든 `data/hanja.txt`, `data/hanja_words.txt.gz`, kengdic(LGPL 2.0 이상)에서 만든 `data/en_ko.txt.gz`입니다. 라이선스: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). 다시 만들려면 `python scripts/make_hanja.py Unihan.zip hanja.txt`, `python scripts/make_english.py kengdic.tsv`.

## 배포용 묶음 만들기

```
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

글꼴을 받고(`third_party\fonts`), `dist\ttukttak-doc-<버전>-windows-x64\` 폴더와 같은 이름의 `.zip`을 만듭니다. [Inno Setup](https://jrsoftware.org/isdl.php) 7이 있으면 설치 파일 `dist\ttukttak-doc-<버전>-setup.exe`도 만듭니다(`installer\ttukttak-doc.iss`). 기본은 "나만 설치"(관리자 권한 없이)이고, hwp·hwpx·docx를 "연결 프로그램" 목록에 넣으며, 기본 프로그램으로 지정하는 것은 설치할 때 고를 수 있습니다(기본은 꺼짐).

태그(`v0.1.0` 등)를 올리면 GitHub Actions(`.github/workflows/release.yml`)가 같은 방법으로 빌드해 릴리스를 만듭니다. 코드 서명: [Code signing policy](CODE_SIGNING_POLICY.md). SignPath Foundation의 무료 서명을 신청할 준비가 되어 있고, 승인 전까지는 서명이 없어 처음 실행할 때 Windows SmartScreen 경고가 뜰 수 있습니다.

C 런타임을 exe 안에 넣어 빌드하므로(`.cargo/config.toml`) Visual C++ 재배포 패키지가 없는 PC에서도 실행됩니다.

## 명령줄로 쓰기 (창 없이)

사람도, 명령을 실행할 수 있는 AI(Claude Code 등)도 창 없이 문서를 읽고 만들고 바꿉니다.
`ttukttak-doc --help`가 사용법을, `--markdown`이 Markdown으로 문서 쓰는 법을 보여 줍니다.

```
ttukttak-doc --convert 보고서.md 보고서.hwpx --font 나눔고딕 --size 11   # Markdown(.md)·글(.txt)로 새 문서 (.hwpx .docx .pdf)
ttukttak-doc --convert 문서.hwp 문서.docx         # 형식 바꾸기 (hwp·hwpx·docx → hwpx·docx·pdf)
ttukttak-doc --replace 양식.hwpx 결과.hwpx {이름} 홍길동 {날짜} "5월 2일"   # 찾아 바꾸기 (양식 채우기)
ttukttak-doc --info 문서.hwpx                     # 쪽 수, 표, 그림, 글꼴, 문단 목록을 JSON으로
ttukttak-doc --text 문서.hwp                      # 글자만
ttukttak-doc --shot 문서.docx 쪽.png 2            # 2쪽을 그림으로
```

Markdown은 제목, 진하게·기울임·취소선, 목록, 인용, 코드, 표, 그림, 새 쪽(`\newpage`)을 옮깁니다.
`--replace`는 하나도 못 찾은 글자가 있으면 종료 코드 1로 끝납니다.
`--font 바탕`은 모든 글자를 그 글꼴로, `--size 12`는 Markdown으로 만들 때 본문 크기(제목은 비례)를 정합니다.
설치된 글꼴 이름은 `ttukttak-doc --fonts 고딕`처럼 찾습니다.

## AI로 문서 만들기 (MCP)

`ttukttak-doc --mcp`는 MCP(Model Context Protocol) 서버로 돌아갑니다. Claude 같은 AI가 Markdown으로 내용을
넣어 문서를 만들고, 양식을 채우고, 쪽을 그림으로 보며 확인한 뒤 hwpx·docx·pdf로 저장합니다. 창은 뜨지 않습니다.

```
claude mcp add ttukttak-doc -- "C:\경로\ttukttak-doc.exe" --mcp
```

도구: `write_markdown`(새로 쓰기·덧붙이기, 글꼴·크기), `open_document`, `document_info`, `read_text`,
`replace_text`(양식 채우기), `set_font`, `list_fonts`, `render_page`(쪽을 그림으로), `save_document`.

## 코드 구조

[Feature-Sliced Design](https://feature-sliced.design)을 따릅니다. 위 레이어는 아래 레이어만 쓰고, 같은 레이어의 기능끼리는 서로 쓰지 않습니다(`cargo test`의 `layers` 시험이 확인).

```
src/
  app/        창 전체: 상태, 키보드, 파일, 탭, 도구 모음, 문서 보기, 점검용 실행(checks)
  widgets/    값만 받아 그리고 누른 일을 돌려주는 덩어리: 상태 표시줄, 탭 막대
  features/   사용자가 하는 일 하나씩
              translate, hanja, han_eng_fix, find_replace, page_setup, header_footer,
              text_color, font_pick, font_size, format_painter, insert_symbol, insert_date,
              insert_picture, picture_size, table, save_format, recovery, recent_files
  entities/   document (모델, 배치, 그리기, hwp·hwpx·docx·pdf 읽고 쓰기)
              editor (커서, 고치기, 되돌리기, 목록, 표, 그림, 쪽)
  shared/     ui (테마, 아이콘, 버튼) · lib (글꼴, xml, 문자 종류, 자판 변환)
data/         한자·영한 사전 자료
```

각 기능 안은 `ui`(화면), `model`(문서에 하는 일), `api`(바깥 서비스), `lib`(도움 함수)로 나눕니다.

## 라이선스

GPL-3.0-or-later. hwp(OLE) 읽기는 cfb(MIT), 압축은 zip·flate2(MIT/Apache-2.0), XML은 quick-xml(MIT), 글자 모양 다듬기는 rustybuzz(MIT), 그리기는 tiny-skia(BSD-3-Clause)를 씁니다. 함께 들어 있는 자료(한자 사전)의 라이선스는 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)에 있습니다.
