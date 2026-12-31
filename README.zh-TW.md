# 漣音 · Ripple

[English](README.md) · [简体中文](README.zh-CN.md) · **繁體中文** · [日本語](README.ja.md) · [한국어](README.ko.md)

漣音是一款可以自架伺服器的即時通訊軟體，支援好友私訊、群組聊天和逐則已讀回條。五款原生用戶端透過 TCP/TLS 連線至 Rust 伺服器，網頁版則透過 WSS 連線至同一服務。六個平台都使用 [Ripple Language](Language/README.md) 定義的二進位 RPC。

[官網](https://www.stupidxp.icu/ripple/) · [下載應用程式](https://www.stupidxp.icu/ripple/#downloads) · [開啟網頁版](https://www.stupidxp.icu/ripple/web/) · [Roy 空間](https://www.stupidxp.icu/)

> 本分支的伺服器與六款用戶端採用全新的 [RL Layer 1](Docs/Protocol.md)，與上一版服務不相容。服務重設後，請更新用戶端並重新註冊。原帳號和聊天記錄不會移轉。上線情況請參閱[部署記錄](Docs/Deployment.md)。

## 開始使用

| 平台 | 安裝與啟動 |
| --- | --- |
| Android 7.0 以上 | 不確定裝置架構時，請下載[通用版 APK](Builds/Android/Ripple.apk)。也可依架構選擇 [arm64-v8a](Builds/Android/Ripple-arm64-v8a.apk)、[armeabi-v7a](Builds/Android/Ripple-armeabi-v7a.apk)、[x86_64](Builds/Android/Ripple-x86_64.apk) 或 [x86](Builds/Android/Ripple-x86.apk)。 |
| Windows x64 桌面版 | 解壓縮 [RippleDesktop.zip](Builds/Windows/RippleDesktop.zip)，執行 `RippleDesktop.exe`。可與手機及命令列版同時登入。詳見[桌面版說明](Client_Windows/README.md)。 |
| Ubuntu x86_64 桌面版 | 解壓縮 [Linux 桌面版](Builds/Linux/Ripple-Desktop-Linux-x86_64.tar.gz)，進入 `Ripple-Desktop` 目錄執行 `./ripple-desktop`。支援 WSLg，需安裝 Python 3、PyGObject 和 GTK 4.8 以上版本，詳見[安裝說明](Client_Linux/desktop/README.md)。 |
| Windows x64 命令列版 | 直接執行 [ripple-email.exe](Builds/Windows/ripple-email.exe)。按 R 註冊、F3 選擇聯絡人、Enter 開始聊天、F1 查看快速鍵。 |
| Linux x86_64 命令列版 | 解壓縮 [Linux 命令列版](Builds/Linux/Ripple-CLI-Linux-x86_64.tar.gz)，進入 `Ripple-CLI` 目錄執行 `./ripple-email`。支援純文字終端機和 WSL，詳見[使用說明](Client_Linux/README.md)。 |
| [網頁版](Client_Web/) | 從[漣音官網](https://www.stupidxp.icu/ripple/)[開啟網頁版](https://www.stupidxp.icu/ripple/web/)，使用現有帳號的電子郵件地址和密碼登入。可瀏覽對話清單、與好友互傳加密文字、在已加入的群組傳送文字訊息，或與 Ripple Bot 對話。支援未讀數、已讀回條、好友輸入狀態和 Bot 思考提示。 |
| 自架伺服器 | 依照[連線與執行說明](Docs/Connection.md)設定 MySQL、TLS 和郵件寄送服務，再啟動 [Rust 伺服器](Server/README.md)。首次改用 RL 前，請先確認[儲存需求](Docs/Database.md)。 |

在 Windows 和 Linux 的[命令列版](Client_CLI/README.md#语言与个人资料)按 F7 切換語言，按 F4 編輯個人資料。裁切大頭貼時，用方向鍵移動選取範圍，按 `+` 或 `-` 縮放。Android 版會為 Ripple Bot 的 AI 回覆排版，一般訊息則保留原文。說明中心介紹了更換裝置或重新登入後，[部分舊訊息無法解密](Docs/PrivateChats.md)的原因。

### 帳號與裝置

官網提供的原生用戶端內建公開 CA 憑證，預設連線至正式服務。首次註冊需使用電子郵件驗證碼，之後以電子郵件地址和密碼登入。使用網頁版前，請先在原生用戶端註冊、新增好友或加入群組。傳送與接收附件、通話、重設密碼及跨裝置同步草稿也請使用原生用戶端。

六個平台可以同時登入，每個平台只保留一個工作階段。在同一平台重新登入會取代先前的工作階段。所有瀏覽器共用一個網頁版登入名額。

「通知中心」集中顯示好友邀請、入群申請及裝置安全提醒。在新裝置的「裝置與安全」中申請[同步加密記錄](Docs/PrivateChats.md#可信设备同步)，再用仍能讀取舊訊息的裝置開啟通知中心。確認兩邊的安全碼完全相同後才同意。命令列版請按 [F8，再按 D](Client_CLI/README.md#通知中心与历史授权)。**換機前，請確認至少還有另一個平台能讀取想保留的記錄。**

在 Android 或 Windows 桌面版的登入畫面選擇[重設密碼](Docs/Email.md#重设密码)，或在命令列版的登入選單按 F。重設密碼會撤銷所有工作階段，各裝置都必須以新密碼重新登入。舊工作階段無法再為新裝置授權。目前沒有離線備份或復原金鑰。

### 傳送第一則訊息

**只有一個帳號也能試用。** 在聯絡人中開啟 **Ripple Bot**，傳送 `/echo 你好` 測試回傳功能。伺服器設定好[智譜 AI](Server/bot/README.md) 後，請先閱讀提示，再傳送 `/agree`，即可直接輸入文字對話。智譜會收到本次訊息和最近最多六輪成功的問答。`/reset` 清除對話脈絡，`/stop` 關閉 AI。圖片、語音和影片只會原樣傳回。

若使用兩個帳號測試，請用使用者 ID 或完整電子郵件地址搜尋對方，送出好友邀請。對方接受後即可私訊。在對話清單查看未讀數，進入對話查看每則訊息的已讀狀態。手機可選擇圖片、錄製語音或圓形影片。命令列版按 Ctrl+O 選擇附件，按 F6 預覽。

與好友私聊時，**已受理**表示伺服器已將加密請求存入佇列，**已傳送**表示訊息已寫入對話。重新連線後，Ripple 會[查詢原請求](Docs/MessageDelivery.md)，並補齊訊息、回條和刪除記錄，無須手動重傳。

## Android 常用操作

- **管理對話**　長按對話進入多選模式，可設為置頂、靜音、封存或刪除。點選左上角的 × 或按返回鍵結束多選。在首頁向右滑動可開啟側邊欄。
- **查看封存對話**　向左滑動對話即可封存。封存入口預設隱藏。在首頁頂端向下拉，等提示變色後放開，再點選「已封存的對話」。在封存頁向左滑動即可將對話移回首頁。
- **與好友通話**　Android 在前景執行時和 Windows 桌面版均支援[一對一語音與視訊通話](Docs/Calls.md)。優先使用直接連線，也可自架 STUN/TURN。使用中繼服務前，請先確認可從外部網路連到伺服器的監聽連接埠與中繼連接埠。
- **搜尋訊息**　在 Android 首頁搜尋已快取的訊息內容，點選結果即可跳到該則訊息。啟動時會在背景更新記錄，離線也能搜尋快取內容。登出會清除此裝置的本機記錄、草稿和寄件匣。
- **群組媒體**　Android 版可傳送圖片、語音和圓形影片，Windows 桌面版可選取媒體檔案。重新加入群組後，仍看不到離開期間的訊息與附件。
- **桌面版媒體**　點選圖片、語音或影片即可在漣音中檢視或播放，傳送前也能預覽。語音訊息泡泡只標示秒數。
- **公開個人簡介**　在個人資料中編輯，最多 140 個字元，留空即可清除。所有登入的使用者都能看到，聯絡人清單的第二行也會顯示。
- **聯絡人備註**　在 Android 好友資料頁或 Windows 桌面版的對話詳細資料中修改。只有自己看得到，清除後會恢復顯示暱稱。
- **接續編輯草稿**　在私訊或群組對話中暫停輸入後，文字草稿會同步到自己的帳號。可在 Android、Windows 桌面版及命令列版繼續編輯。尚未傳送的圖片、語音和影片只保留在本機。
- **查看與更換大頭貼**　點選側邊欄的大頭貼開啟自己的資料，或點選私訊頂端的大頭貼開啟好友資料。在資料頁點選大頭貼可放大檢視，支援雙指縮放及拖曳。點選自己大頭貼旁的相機即可拍照或從相簿選圖，裁切並預覽後再儲存。
- **分享 QR Code**　個人 QR Code 預設使用 ID，手動切換成電子郵件後，掃描者就能看到你的電子郵件地址。開啟個人或群組 QR Code，點選「儲存至相簿」，圖片會存入 `Pictures/Ripple`。

### 刪除對話前

預設刪除對話只會從自己的清單隱藏對話並清除自己的草稿，重新開啟時仍可查看記錄。如果選取的全是已有訊息的私人對話，便可勾選「為對方刪除」。

**勾選並確認後，雙方都會失去確認視窗開啟當下已有的全部對話記錄，包含對方傳送的訊息。** 之後收到的新訊息、對方的草稿及好友關係都會保留。群組對話或混合選取時不提供此選項。

逐則收回訊息時，只能收回自己傳送的內容。刪除或收回都無法移除他人另存的檔案或螢幕截圖。詳見[對話、草稿與機器人](Docs/Dialogs.md)和[訊息處理規則](Docs/Message.md)。

## 開發與自架服務

請先閱讀[開發交接](Docs/Handoff.md)和[專案規範](AGENTS.md)。多數技術文件以簡體中文撰寫。

各平台的[好友私訊文字](Docs/PrivateChats.md)一律使用端對端加密，原生用戶端也會加密私訊附件與同步的草稿。伺服器儲存密文。新登入的裝置預設只能解密登錄金鑰後收到的訊息。核對安全碼並取得另一台裝置的授權後，還可讀取該裝置能解密且仍有權存取的舊私訊。群組對話、機器人訊息、通話記錄及傳遞中繼資料由伺服器處理。

目前支援[群組擁有者編輯資料、入群審核與群組訊息已讀人數統計](Docs/Groups.md)，也有[好友輸入、錄製與 Bot 思考提示](Docs/Protocol.md#私聊动态)。系統允許時，Android 支援[背景來電與訊息通知](Docs/Calls.md#android-后台接收)。後續規劃包括 @ 提及及每則群組訊息的已讀名單。

### 安裝套件與原始碼

`Builds/` 提供 MD3 版 Android 安裝套件、Windows 與 Linux 桌面版和命令列版，以及 [Windows 伺服器](Builds/Windows/ripple-server.exe)。自架服務時，請依照[資料庫說明](Docs/Database.md#初始化与启动)在空白資料庫執行 [Layer 1 建表指令碼](Server/migrations/mysql/0001_layer1.sql)。MD2 版保留在 `dev_m2` 分支。

如果複製儲存庫後取得的只是幾行文字的指標檔，請安裝 [Git LFS](https://git-lfs.com/)，再於儲存庫根目錄執行 `git lfs pull --include="Builds/**"`。

自架網頁版時，請以 HTTPS 提供靜態網頁，並設定反向代理，將同源的 `/ripple/web/rpc` 升級請求透過 TLS 轉送到本機的漣音服務。官網共用 TCP 7444 連接埠，詳見[瀏覽器連線](Docs/Protocol.md#浏览器连接)。

在 Windows x64 首次開啟 Android 專案前，請在儲存庫根目錄執行下列命令還原 [SQLite 原始碼](Client_Android/lib_core/README.md#原生依赖快速恢复)。Rust 直接匯出 JNI 函式，並靜態連結官方 SQLite C 原始碼。每種架構只產生一個自行開發的 `libripple.so`，CameraX 自帶的程式庫則獨立保留。通用版 APK 包含 armeabi-v7a、arm64-v8a、x86 和 x86_64。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

從原始碼建置後，可執行 [launch_client_email.cmd](launch_client_email.cmd) 和 [launch_server.cmd](launch_server.cmd) 啟動用戶端與伺服器。獨立發行套件的 `Ripple.exe` 對應儲存庫內的 `ripple-email.exe`。目前使用的連接埠與上線資訊請參閱[部署記錄](Docs/Deployment.md)。

## 專案結構

| 目錄 | 用途 |
| --- | --- |
| [Language](Language/README.md) | 自行開發的 RL 編譯器、二進位執行階段程式庫及範例 |
| [Protocol](Protocol/) | RL 協定定義、共用的 Rust 訊框編解碼器、TLS 與互通性檢查 |
| [Server](Server/) | Rust/Tokio 伺服器、電子郵件驗證、訊息與工作階段同步、機器人及 MySQL 8.4 儲存 |
| [Client_Core](Client_Core/) | Android、兩款桌面版與兩款命令列版共用的 Rust 通訊核心 |
| [Client_Android](Client_Android/) | Android 7.0 以上，採用 Material Design 3、MVP、Kotlin 版面配置和 Java/JNI 橋接 |
| [Client_CLI](Client_CLI/) | Rust 命令列用戶端，提供 `probe` 連線檢查、`login` 電子郵件登入和 `ripple-email` 獨立發行程式 |
| [Client_Linux](Client_Linux/) | Linux x86_64 的 [GTK 桌面版](Client_Linux/desktop/)與共用 Client_CLI 原始碼的命令列版 |
| [Client_Windows](Client_Windows/) | 原生 Rust 桌面版，採用 Win32、Direct2D、DirectWrite 和系統文字輸入控制項 |
| [Client_Web](Client_Web/) | HTTPS 網頁、WSS 連線、瀏覽器端 RL 編解碼及好友私訊文字加密 |
| [Builds](Builds/) | 由 Git LFS 管理的 Android 四種架構版和通用版、Windows 桌面版、命令列版與伺服器，以及 Linux 桌面版和命令列版壓縮檔 |
| [Website](Website/) | Roy 空間、漣音官網及[下載檔案發佈說明](Docs/Website.md) |
| [Docs](Docs/) | 交接、設計、驗收及已確認的產品決策 |

[設計與驗收](Docs/Design.md) · [架構](Docs/Architecture.md) · [通訊協定](Docs/Protocol.md) · [訊息處理](Docs/Message.md) · [同步](Docs/Synchronization.md) · [安全性](Docs/Security.md) · [資料庫](Docs/Database.md) · [Android](Docs/Android.md)

## 設計參考與致謝

感謝 [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) 提供的通訊協定設計參考，尤其是由兩個使用者 ID 推導出固定私人對話 ID 的方法。漣音獨立定義通訊協定、逐則回條與同步邏輯。

Android 互動設計參考 [Reader](https://github.com/iqosjay/Reader)，掃碼介面參考 [MFA](https://github.com/iqosjay/MFA)。訊息輸入、長按操作及已讀標記參考 [Telegram Android 的 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)。Android 與 Windows 桌面版共用其靜態表情圖示和 Unicode 對照表。來源、授權與公開發行前的注意事項請參閱[離線表情圖示](Docs/Emoji.md)。

## 開放原始碼授權

Copyright © 2026 Roy (iqosjay)

漣音自行開發的程式碼依 [GNU General Public License v3.0](LICENSE)（SPDX `GPL-3.0-only`）授權。第三方元件和素材保留各自的授權與著作權聲明。

Android 專案包含 [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0)，採用 Apache-2.0 授權。請保留上游指令碼中的聲明與 Wrapper JAR 內的授權條文。

Android 的 Debug 和 Release 版共用 [Reader 的公開簽署金鑰庫](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)。任何人都能使用此身分簽署套件，請從可信任的來源下載。詳見[簽署說明](Docs/Android.md)。
