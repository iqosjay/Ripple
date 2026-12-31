# Ripple

[English](README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · **한국어**

Ripple은 직접 서버를 운영할 수 있는 메신저입니다. 친구와의 개인 대화, 그룹 대화, 메시지별 읽음 확인을 지원합니다. 네이티브 클라이언트 5종은 TCP/TLS로, 웹 버전은 WSS로 같은 Rust 서버에 연결합니다. 여섯 클라이언트 모두 [Ripple Language](Language/README.md)로 정의한 바이너리 RPC를 사용합니다.

[공식 사이트](https://www.stupidxp.icu/ripple/) · [다운로드](https://www.stupidxp.icu/ripple/#downloads) · [웹 버전 열기](https://www.stupidxp.icu/ripple/web/) · [Roy Space](https://www.stupidxp.icu/)

> 이 브랜치의 서버와 여섯 클라이언트는 새로운 [RL Layer 1](Docs/Protocol.md)을 사용하며 이전 서비스와 호환되지 않습니다. 서비스 초기화 후 앱을 업데이트하고 다시 가입하세요. 기존 계정과 대화 기록은 이전되지 않습니다. 공개 현황은 [배포 기록](Docs/Deployment.md)에서 확인할 수 있습니다.

## 시작하기

| 플랫폼 | 설치 및 실행 |
| --- | --- |
| Android 7.0 이상 | 기기의 CPU 아키텍처를 모르면 [통합 APK](Builds/Android/Ripple.apk)를 받으세요. [arm64-v8a](Builds/Android/Ripple-arm64-v8a.apk), [armeabi-v7a](Builds/Android/Ripple-armeabi-v7a.apk), [x86_64](Builds/Android/Ripple-x86_64.apk), [x86](Builds/Android/Ripple-x86.apk) 전용 APK도 있습니다. |
| Windows 데스크톱(x64) | [RippleDesktop.zip](Builds/Windows/RippleDesktop.zip)의 압축을 풀고 `RippleDesktop.exe`를 실행하세요. 휴대폰과 CLI에도 동시에 로그인할 수 있습니다. [데스크톱 안내서](Client_Windows/README.md)를 참고하세요. |
| Ubuntu 데스크톱(x86_64) | [Linux 데스크톱 패키지](Builds/Linux/Ripple-Desktop-Linux-x86_64.tar.gz)의 압축을 풀고 `Ripple-Desktop` 디렉터리에서 `./ripple-desktop`을 실행하세요. WSLg를 지원하며 Python 3, PyGObject, GTK 4.8 이상이 필요합니다. [설치 방법](Client_Linux/desktop/README.md)을 참고하세요. |
| Windows CLI(x64) | [ripple-email.exe](Builds/Windows/ripple-email.exe)를 실행하세요. R로 가입하고 F3으로 연락처를 선택한 다음 Enter로 대화를 시작하세요. F1을 누르면 단축키가 표시됩니다. |
| Linux CLI(x86_64) | [Linux CLI 패키지](Builds/Linux/Ripple-CLI-Linux-x86_64.tar.gz)의 압축을 풀고 `Ripple-CLI` 디렉터리에서 `./ripple-email`을 실행하세요. 그래픽 환경이 없는 터미널과 WSL에서도 사용할 수 있습니다. [사용 안내서](Client_Linux/README.md)를 참고하세요. |
| [웹 버전](Client_Web/) | [공식 사이트](https://www.stupidxp.icu/ripple/)에서 [웹 버전을 열고](https://www.stupidxp.icu/ripple/web/) 기존 계정의 이메일 주소와 비밀번호로 로그인하세요. 대화 목록을 확인하고, 친구와 암호화된 텍스트를 주고받고, 참여 중인 그룹에 글을 보내거나 Ripple Bot과 대화할 수 있습니다. 읽지 않은 메시지 수, 읽음 여부, 상대방의 입력 상태와 Bot의 생각 중 표시도 지원합니다. |
| 직접 서버 운영 | [연결 및 실행 안내서](Docs/Connection.md)에 따라 MySQL, TLS, 이메일 발송 서비스를 설정한 후 [Rust 서버](Server/README.md)를 시작하세요. 처음 RL로 전환하기 전에 [저장소 요구 사항](Docs/Database.md)을 확인하세요. |

[Windows와 Linux CLI](Client_CLI/README.md#语言与个人资料)에서 F7을 누르면 언어를 바꾸고 F4를 누르면 프로필을 편집할 수 있습니다. 프로필 사진을 자를 때는 방향키로 영역을 움직이고 `+` 또는 `-`로 확대하거나 축소하세요. Android 앱은 Ripple Bot의 AI 답변을 읽기 좋게 정리하고 일반 메시지는 원문 그대로 표시합니다. 기기 변경이나 재로그인 후 [일부 기록을 복호화할 수 없는 이유](Docs/PrivateChats.md)는 도움말 센터에서도 확인할 수 있습니다.

### 계정과 기기

공식 네이티브 앱에는 공개 CA 인증서가 포함되어 있으며 기본적으로 공식 서버에 연결됩니다. 가입할 때는 이메일로 받은 인증 코드를 입력하고, 이후에는 이메일 주소와 비밀번호로 로그인하세요. 웹 버전을 사용하기 전에 네이티브 앱에서 가입하고 친구를 추가하거나 그룹에 참여하세요. 첨부 파일 송수신, 통화, 비밀번호 재설정, 기기 간 초안 동기화도 네이티브 앱에서 이용할 수 있습니다.

여섯 플랫폼에 동시에 로그인할 수 있습니다. 플랫폼마다 세션을 하나씩 유지하며 같은 플랫폼에서 다시 로그인하면 이전 세션이 교체됩니다. 브라우저가 달라도 웹 로그인은 하나만 유지됩니다.

**알림 센터**에서 친구 요청, 그룹 가입 요청, 기기 보안 알림을 확인할 수 있습니다. 새 기기의 **기기 및 보안**에서 [암호화된 대화 기록 동기화](Docs/PrivateChats.md#可信设备同步)를 요청하세요. 이전 메시지를 읽을 수 있는 기기에서 알림 센터를 열고 두 화면의 보안 코드가 완전히 일치할 때만 승인하세요. CLI에서는 [F8을 누른 다음 D](Client_CLI/README.md#通知中心与历史授权)를 누르세요. **기기를 바꾸기 전에 꼭 보관할 기록을 다른 플랫폼에서도 읽을 수 있는지 확인하세요.**

Android 또는 Windows 데스크톱 로그인 화면에서 [비밀번호 재설정](Docs/Email.md#重设密码)을 선택하거나 CLI 로그인 메뉴에서 F를 누르세요. 비밀번호를 재설정하면 모든 세션이 종료되므로 각 기기에서 새 비밀번호로 다시 로그인해야 합니다. 이전 세션으로는 새 기기의 동기화 요청을 승인할 수 없습니다. 오프라인 백업이나 복구 키는 제공하지 않습니다.

### 첫 메시지 보내기

**계정이 하나만 있어도 시험해 볼 수 있습니다.** 연락처에서 **Ripple Bot**을 열고 `/echo 안녕하세요`를 보내면 같은 문장이 돌아옵니다. 서버에 [Zhipu AI(智谱)](Server/bot/README.md)가 설정되어 있다면 안내를 읽고 `/agree`를 보낸 후 일반 텍스트로 대화할 수 있습니다. Zhipu에는 현재 메시지와 최근에 정상적으로 주고받은 최대 여섯 쌍의 질문과 답변이 전송됩니다. `/reset`으로 대화 맥락을 지우고 `/stop`으로 AI를 끌 수 있습니다. 사진, 음성, 동영상은 그대로 돌려줍니다.

계정 두 개로 테스트할 때는 사용자 ID나 전체 이메일 주소로 상대방을 검색해 친구 요청을 보내세요. 상대방이 수락하면 개인 대화를 시작할 수 있습니다. 대화 목록에서 읽지 않은 메시지 수를, 대화 화면에서 메시지별 읽음 여부를 확인하세요. 휴대폰에서는 사진을 선택하거나 음성 메시지와 원형 동영상 메시지를 녹음·녹화할 수 있습니다. CLI에서는 Ctrl+O로 파일을 선택하고 F6으로 첨부 파일을 미리 볼 수 있습니다.

친구와의 개인 대화에서 **접수 완료**는 서버가 암호화된 요청을 대기열에 저장했다는 뜻이며 **전송 완료**는 메시지가 대화에 기록됐다는 뜻입니다. 연결이 복구되면 Ripple이 [원래 요청을 확인하고](Docs/MessageDelivery.md) 메시지, 전달 및 읽음 상태, 삭제 내역을 동기화합니다. 직접 다시 보낼 필요가 없습니다.

## Android 주요 기능

- **대화 관리** 대화를 길게 누르면 여러 대화를 선택해 상단에 고정하거나 알림을 끄고, 보관하거나 삭제할 수 있습니다. 왼쪽 위의 × 또는 뒤로 가기를 누르면 선택 모드가 끝납니다. 홈 화면을 오른쪽으로 밀면 사이드 메뉴가 열립니다.
- **보관된 대화 찾기** 대화를 왼쪽으로 밀면 보관됩니다. 보관함은 기본적으로 숨겨져 있습니다. 대화 목록 맨 위에서 아래로 당기다가 안내 문구의 색이 바뀌면 손을 떼고 **보관된 대화**를 누르세요. 보관함에서 대화를 왼쪽으로 밀면 홈 화면으로 돌아옵니다.
- **친구와 통화** Android 앱이 화면에 열려 있을 때와 Windows 데스크톱에서 [일대일 음성 및 영상 통화](Docs/Calls.md)를 사용할 수 있습니다. 먼저 직접 연결을 시도합니다. STUN/TURN 서버를 직접 운영할 수도 있습니다. 중계 기능을 쓰기 전에 외부 인터넷에서 수신 포트와 중계 포트에 연결할 수 있는지 확인하세요.
- **메시지 검색** 홈 화면에서 기기에 캐시된 메시지 본문을 검색하고 결과를 누르면 해당 메시지로 이동합니다. 앱이 시작되면 백그라운드에서 기록을 갱신합니다. 오프라인에서도 캐시된 메시지를 검색할 수 있습니다. 로그아웃하면 이 기기의 대화 기록, 초안, 보낼 편지함이 지워집니다.
- **그룹 미디어** Android에서는 사진, 음성 메시지, 원형 동영상 메시지를 보낼 수 있고 Windows 데스크톱에서는 미디어 파일을 선택할 수 있습니다. 그룹에서 나갔다가 다시 들어와도 그동안 오간 메시지와 첨부 파일은 볼 수 없습니다.
- **데스크톱 미디어** 사진, 음성, 동영상을 클릭하면 Ripple에서 바로 보거나 재생할 수 있습니다. 보내기 전에 미리 볼 수도 있습니다. 음성 메시지 말풍선에는 재생 시간만 초 단위로 표시됩니다.
- **공개 소개글** 내 프로필에서 최대 140자까지 작성할 수 있습니다. 비워 두면 삭제됩니다. 로그인한 모든 사용자가 볼 수 있으며 연락처 목록의 두 번째 줄에 표시됩니다.
- **나만 보는 연락처 이름** Android에서는 친구 프로필에서, Windows 데스크톱에서는 대화 상세 정보에서 변경하세요. 나에게만 보이며 지우면 원래 닉네임이 다시 표시됩니다.
- **초안 이어 쓰기** 개인 대화나 그룹 대화에서 입력을 멈추면 텍스트 초안이 내 계정에 동기화됩니다. Android, Windows 데스크톱, CLI에서 이어 쓸 수 있습니다. 보내지 않은 사진, 음성, 동영상은 현재 기기에만 저장됩니다.
- **프로필 사진 보기 및 변경** 사이드 메뉴의 내 사진이나 개인 대화 상단의 상대방 사진을 누르면 프로필이 열립니다. 사진을 누른 뒤 두 손가락으로 확대하거나 드래그해서 살펴보세요. 내 사진 옆의 카메라를 누르면 새로 촬영하거나 갤러리에서 고른 사진을 자르고 미리 본 뒤 저장할 수 있습니다.
- **QR 코드 공유** 개인 QR 코드는 기본적으로 ID를 사용합니다. 이메일로 전환하면 코드를 스캔한 사람에게 이메일 주소가 보입니다. 개인 또는 그룹 QR 코드를 열고 **갤러리에 저장**을 누르면 이미지가 `Pictures/Ripple`에 저장됩니다.

### 대화를 삭제하기 전에

기본 설정으로 대화를 삭제하면 내 목록에서 대화가 사라지고 내 초안이 삭제됩니다. 다시 열면 기록을 볼 수 있습니다. 메시지가 있는 개인 대화만 선택한 경우 **상대방의 대화 기록도 삭제**를 선택할 수 있습니다.

**이 옵션을 선택하고 확인하면 확인창을 열었을 때까지의 대화 기록이 양쪽 모두에서 삭제됩니다. 상대방이 보낸 메시지도 포함됩니다.** 이후에 도착한 메시지, 상대방의 초안, 친구 관계는 그대로 유지됩니다. 그룹 대화가 하나라도 포함되면 이 옵션이 표시되지 않습니다.

개별 메시지의 전송 취소는 자신이 보낸 메시지에만 적용됩니다. 상대방이 따로 저장한 파일과 스크린샷은 삭제하거나 전송을 취소해도 사라지지 않습니다. [대화, 초안 및 Bot](Docs/Dialogs.md)과 [메시지 처리 규칙](Docs/Message.md)을 참고하세요.

## 개발 및 자체 호스팅

먼저 [인수인계 문서](Docs/Handoff.md)와 [프로젝트 규칙](AGENTS.md)을 읽어 보세요. 기술 문서는 대부분 중국어 간체로 작성되어 있습니다.

모든 클라이언트는 [친구 간 개인 텍스트 메시지](Docs/PrivateChats.md)에 항상 종단 간 암호화를 적용합니다. 네이티브 앱은 개인 대화의 첨부 파일과 동기화하는 초안도 암호화합니다. 서버는 암호문을 저장합니다. 새 기기에서는 처음에 키 등록 이후 받은 메시지만 복호화할 수 있습니다. 다른 기기에서 보안 코드를 대조하고 동기화를 승인하면 그 기기에서 복호화할 수 있고 여전히 열람 권한이 있는 이전 메시지도 읽을 수 있습니다. 그룹 대화, Bot 메시지, 통화 기록, 전송 메타데이터는 서버에서 처리합니다.

[그룹 소유자의 그룹 정보 수정, 가입 승인, 메시지별 읽은 사람 수 집계](Docs/Groups.md)와 [입력, 녹음, 녹화 및 Bot의 생각 중 표시](Docs/Protocol.md#私聊动态)를 지원합니다. Android에서는 시스템이 허용하는 경우 [백그라운드에서 수신 전화와 메시지 알림](Docs/Calls.md#android-后台接收)을 받을 수 있습니다. 향후 @멘션과 그룹 메시지별 읽은 사람 목록을 추가할 예정입니다.

### 배포 패키지와 소스 코드

`Builds/`에는 MD3 기반 Android APK, Windows 및 Linux 데스크톱 앱과 CLI, [Windows 서버](Builds/Windows/ripple-server.exe)가 있습니다. 서버를 직접 운영하려면 [데이터베이스 설정 안내](Docs/Database.md#初始化与启动)에 따라 빈 데이터베이스에서 [Layer 1 테이블 생성 스크립트](Server/migrations/mysql/0001_layer1.sql)를 실행하세요. MD2 버전은 `dev_m2` 브랜치에 있습니다.

저장소를 복제했는데 패키지 대신 몇 줄짜리 포인터 파일만 있다면 [Git LFS](https://git-lfs.com/)를 설치한 후 저장소 루트에서 `git lfs pull --include="Builds/**"`을 실행하세요.

웹 버전을 직접 운영하려면 HTTPS로 정적 파일을 제공하세요. 같은 출처에서 `/ripple/web/rpc`로 들어오는 연결 업그레이드 요청은 리버스 프록시가 TLS를 통해 로컬 Ripple 서버로 전달하도록 설정합니다. 공식 사이트는 TCP 포트 7444를 함께 사용합니다. [브라우저 연결](Docs/Protocol.md#浏览器连接)을 참고하세요.

Windows x64에서 Android 프로젝트를 처음 열기 전에 저장소 루트에서 다음 명령으로 [SQLite 소스 코드](Client_Android/lib_core/README.md#原生依赖快速恢复)를 복원하세요. Rust는 JNI 함수를 직접 내보내고 공식 SQLite C 소스를 정적으로 링크합니다. ABI마다 자체 라이브러리인 `libripple.so`를 하나만 생성하며 CameraX 라이브러리는 별도로 유지합니다. 통합 APK에는 armeabi-v7a, arm64-v8a, x86, x86_64가 포함됩니다.

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

소스에서 빌드한 후 [launch_client_email.cmd](launch_client_email.cmd)와 [launch_server.cmd](launch_server.cmd)로 클라이언트와 서버를 실행할 수 있습니다. 독립 배포 패키지의 `Ripple.exe`는 저장소의 `ripple-email.exe`에 해당합니다. 현재 포트와 배포 내역은 [배포 기록](Docs/Deployment.md)을 참고하세요.

## 저장소 구성

| 디렉터리 | 역할 |
| --- | --- |
| [Language](Language/README.md) | 자체 RL 컴파일러, 바이너리 런타임 및 예제 |
| [Protocol](Protocol/) | RL 정의, 공용 Rust 프레임 코덱, TLS 및 상호 운용성 테스트 |
| [Server](Server/) | Rust/Tokio 서버, 이메일 인증, 메시지 및 세션 동기화, Bot, MySQL 8.4 저장소 |
| [Client_Core](Client_Core/) | Android와 Windows 및 Linux의 데스크톱 앱과 CLI가 공유하는 Rust 통신 코어 |
| [Client_Android](Client_Android/) | Android 7.0 이상, Material Design 3, MVP, Kotlin 레이아웃, Java/JNI 브리지 |
| [Client_CLI](Client_CLI/) | Rust 터미널 클라이언트. 연결 확인용 `probe`, 이메일 계정용 `login`, 독립 배포용 `ripple-email` 제공 |
| [Client_Linux](Client_Linux/) | Linux x86_64용 [GTK 데스크톱 앱](Client_Linux/desktop/) 및 Client_CLI 소스를 공유하는 터미널 버전 |
| [Client_Windows](Client_Windows/) | Win32, Direct2D, DirectWrite 및 시스템 입력 컨트롤을 사용하는 Rust 네이티브 데스크톱 앱 |
| [Client_Web](Client_Web/) | HTTPS 페이지, WSS 연결, 브라우저 RL 코덱, 개인 대화 텍스트 암호화 |
| [Builds](Builds/) | Git LFS로 관리하는 Android 아키텍처별 APK 4종과 통합 APK, Windows 데스크톱 앱, CLI 및 서버, Linux 데스크톱 앱과 CLI 압축 파일 |
| [Website](Website/) | Roy Space, Ripple 공식 사이트, [다운로드 파일 게시 안내](Docs/Website.md) |
| [Docs](Docs/) | 인수인계, 디자인, 검수 기준 및 제품 관련 결정 사항 |

[디자인 및 검수](Docs/Design.md) · [아키텍처](Docs/Architecture.md) · [프로토콜](Docs/Protocol.md) · [메시지](Docs/Message.md) · [동기화](Docs/Synchronization.md) · [보안](Docs/Security.md) · [데이터베이스](Docs/Database.md) · [Android](Docs/Android.md)

## 참고한 프로젝트와 감사의 말

프로토콜 설계에는 [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto)를 참고했습니다. 특히 두 사용자 ID로 항상 같은 개인 대화 ID를 만드는 방식이 도움이 되었습니다. Ripple은 통신 프로토콜, 메시지별 읽음 확인, 동기화 로직을 독자적으로 정의합니다.

Android 상호 작용은 [Reader](https://github.com/iqosjay/Reader)를, QR 코드 스캔 화면은 [MFA](https://github.com/iqosjay/MFA)를 참고했습니다. 메시지 입력, 길게 눌러 실행하는 작업, 읽음 표시는 [Telegram Android의 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)를 참고했습니다. Android와 Windows 데스크톱은 해당 프로젝트의 정적 이모지 이미지와 유니코드 매핑을 함께 사용합니다. 출처, 라이선스, 공개 배포 전 주의 사항은 [오프라인 이모지](Docs/Emoji.md)를 참고하세요.

## 라이선스

Copyright © 2026 Roy (iqosjay)

Ripple이 자체 개발한 코드는 [GNU General Public License v3.0](LICENSE)(SPDX `GPL-3.0-only`)에 따라 배포합니다. 제삼자 구성 요소와 리소스는 각각의 라이선스와 저작권 고지를 유지합니다.

Android 프로젝트에는 Apache-2.0 라이선스의 [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0)이 포함되어 있습니다. 원본 스크립트의 고지와 Wrapper JAR 안의 라이선스 문구를 유지하세요.

Android Debug와 Release 빌드는 [Reader의 공개 서명 키 저장소](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)를 공유합니다. 누구나 같은 키로 서명할 수 있으므로 신뢰할 수 있는 출처에서만 APK를 받으세요. [서명 안내](Docs/Android.md)를 참고하세요.
