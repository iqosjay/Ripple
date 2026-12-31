# Ripple

[English](README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · **日本語** · [한국어](README.ko.md)

Ripple は、自分のサーバーでも運用できるメッセージアプリです。友だちとの個別チャットやグループチャットに対応し、メッセージごとに既読を確認できます。5 つのネイティブクライアントは TCP/TLS で、Web 版は WSS で同じ Rust サーバーに接続します。どのクライアントも [Ripple Language](Language/README.md) で定義したバイナリ RPC を使います。

[公式サイト](https://www.stupidxp.icu/ripple/) · [ダウンロード](https://www.stupidxp.icu/ripple/#downloads) · [Web 版を開く](https://www.stupidxp.icu/ripple/web/) · [Roy Space](https://www.stupidxp.icu/)

> このブランチのサーバーと全 6 クライアントは、新しい [RL Layer 1](Docs/Protocol.md) を使用します。以前のサービスとの互換性はありません。サービスのリセット後にアプリを更新し、再登録してください。以前のアカウントやチャット履歴は引き継がれません。公開状況は[デプロイ記録](Docs/Deployment.md)で確認できます。

## はじめに

| プラットフォーム | インストールと起動 |
| --- | --- |
| Android 7.0 以降 | 端末の CPU アーキテクチャがわからない場合は[ユニバーサル APK](Builds/Android/Ripple.apk) を選んでください。[arm64-v8a](Builds/Android/Ripple-arm64-v8a.apk)、[armeabi-v7a](Builds/Android/Ripple-armeabi-v7a.apk)、[x86_64](Builds/Android/Ripple-x86_64.apk)、[x86](Builds/Android/Ripple-x86.apk) 向けの個別 APK もあります。 |
| Windows デスクトップ版（x64） | [RippleDesktop.zip](Builds/Windows/RippleDesktop.zip) を展開し、`RippleDesktop.exe` を実行します。スマートフォンや CLI と同時にログインできます。詳しくは[デスクトップ版のガイド](Client_Windows/README.md)をご覧ください。 |
| Ubuntu デスクトップ版（x86_64） | [Linux デスクトップ版](Builds/Linux/Ripple-Desktop-Linux-x86_64.tar.gz)を展開し、`Ripple-Desktop` ディレクトリで `./ripple-desktop` を実行します。WSLg に対応しています。Python 3、PyGObject、GTK 4.8 以降が必要です。[インストール手順](Client_Linux/desktop/README.md)をご覧ください。 |
| Windows CLI（x64） | [ripple-email.exe](Builds/Windows/ripple-email.exe) を起動します。R で新規登録、F3 で連絡先を選択、Enter でチャットを開始します。F1 でショートカットを確認できます。 |
| Linux CLI（x86_64） | [Linux CLI](Builds/Linux/Ripple-CLI-Linux-x86_64.tar.gz) を展開し、`Ripple-CLI` ディレクトリで `./ripple-email` を実行します。端末のみの環境でも WSL でも使えます。詳しくは[利用ガイド](Client_Linux/README.md)をご覧ください。 |
| [Web 版](Client_Web/) | [公式サイト](https://www.stupidxp.icu/ripple/)から [Web 版を開き](https://www.stupidxp.icu/ripple/web/)、登録済みのメールアドレスとパスワードでログインします。チャット一覧の閲覧、友だちとの暗号化テキストの送受信、参加済みグループへの投稿、Ripple Bot との会話ができます。未読件数、既読、相手の入力中や Bot の思考中の表示にも対応しています。 |
| 自分でサーバーを運用する場合 | [接続と起動の手順](Docs/Connection.md)に従って MySQL、TLS、メール送信を設定し、[Rust サーバー](Server/README.md)を起動します。初めて RL に切り替える前に[ストレージ要件](Docs/Database.md)をご確認ください。 |

[Windows と Linux の CLI](Client_CLI/README.md#语言与个人资料) では、F7 で言語を切り替え、F4 でプロフィールを編集できます。プロフィール画像を切り抜くときは、矢印キーで範囲を移動し、`+` と `-` で拡大・縮小します。Android 版では Ripple Bot の AI 回答を読みやすく整形し、通常のメッセージは原文のまま表示します。端末の変更や再ログイン後に[一部の履歴を復号できない理由](Docs/PrivateChats.md)はヘルプセンターでも説明しています。

### アカウントと端末

公式のネイティブアプリには公開 CA 証明書が組み込まれており、初期設定では公式サーバーに接続します。登録時にメールで届く確認コードを入力してください。以降はメールアドレスとパスワードでログインできます。Web 版を使う前に、ネイティブアプリで登録し、友だちの追加やグループへの参加を済ませてください。添付ファイルの送受信、通話、パスワードの再設定、下書きの同期もネイティブアプリで行います。

6 つのプラットフォームに同時にログインできます。各プラットフォームで有効なセッションは 1 つです。同じプラットフォームで再度ログインすると、以前のセッションが置き換わります。別のブラウザーからのログインも同じ Web 版として扱われます。

「通知センター」には友だち申請、グループ参加申請、端末のセキュリティ通知が届きます。新しい端末の「端末とセキュリティ」から[暗号化された履歴の同期](Docs/PrivateChats.md#可信设备同步)を申請します。以前のメッセージを読める端末で通知センターを開き、両方の画面に表示されたセキュリティコードが完全に一致した場合にだけ承認してください。CLI では [F8、続いて D](Client_CLI/README.md#通知中心与历史授权) を押します。**機種変更の前に、別のプラットフォームで必要な履歴を読めることを確認してください。**

Android 版または Windows デスクトップ版のログイン画面で[パスワードを再設定](Docs/Email.md#重设密码)を選択するか、CLI のログインメニューで F を押します。再設定すると全セッションが無効になり、各端末で新しいパスワードを使ってログインし直す必要があります。以前のセッションから新しい端末への同期は承認できなくなります。オフラインバックアップや復旧キーはありません。

### 最初のメッセージを送る

**アカウントが 1 つでも試せます。** 連絡先から **Ripple Bot** を開き、`/echo こんにちは` を送ると、同じ文が返ってきます。サーバーに [Zhipu AI（智譜）](Server/bot/README.md) が設定されていれば、案内を読んで `/agree` を送った後は通常の文章で会話できます。Zhipu には今回のテキストと直近の応答が完了した最大 6 往復分の会話が送信されます。`/reset` で会話のコンテキストを消去し、`/stop` で AI を無効にします。画像、音声、動画はそのまま送り返されます。

2 つのアカウントで試す場合は、ユーザー ID または完全なメールアドレスで相手を検索し、友だち申請を送ります。承認されたら個別チャットを開きます。一覧では未読件数、チャット内ではメッセージごとの既読を確認できます。スマートフォンでは写真の選択、音声の録音、丸い画面での動画撮影ができます。CLI では Ctrl+O でファイルを選び、F6 で添付ファイルをプレビューします。

友だちとの個別チャットでは、**受付済み**は暗号化したリクエストがサーバーのキューに保存された状態、**送信済み**はメッセージが会話に記録された状態です。再接続すると Ripple が[元のリクエストを確認](Docs/MessageDelivery.md)し、メッセージ、配信・既読状況、削除を同期します。手動で再送する必要はありません。

## Android の基本操作

- **チャットを管理する**　チャットを長押しすると複数選択でき、まとめて固定、ミュート、アーカイブ、削除ができます。左上の × または戻るボタンで選択を解除します。ホーム画面を右にスワイプするとサイドメニューが開きます。
- **アーカイブを開く**　チャットを左にスワイプするとアーカイブされます。通常は非表示のため、一覧の先頭で下に引き、案内の色が変わったら指を離して「アーカイブ済みチャット」をタップします。アーカイブ内で左にスワイプすると元の一覧に戻せます。
- **友だちと通話する**　Android 版を前面で使っているときと Windows デスクトップ版では、[1 対 1 の音声通話とビデオ通話](Docs/Calls.md)ができます。まず直接接続を試みます。自前の STUN/TURN も利用できます。中継を使う前に、インターネットから待ち受けポートと中継ポートに接続できることを確認してください。
- **メッセージを検索する**　ホーム画面でキャッシュ済みの本文を検索し、結果をタップして該当箇所に移動します。起動時にバックグラウンドで履歴を更新します。キャッシュはオフラインでも検索できます。ログアウトすると、この端末の履歴、下書き、送信トレイが消去されます。
- **グループにメディアを送る**　Android 版では画像、音声、動画メッセージを送信でき、Windows デスクトップ版ではメディアファイルを選択できます。グループに再参加しても、退会中のメッセージや添付ファイルは表示されません。
- **デスクトップでメディアを確認する**　画像、音声、動画をクリックすると Ripple 内で表示または再生できます。送信前のプレビューも可能です。音声の吹き出しには再生時間が秒数で表示されます。
- **自己紹介を公開する**　プロフィールで 140 文字まで入力でき、空欄で消去できます。ログイン中のユーザーは誰でも閲覧でき、連絡先一覧の 2 行目にも表示されます。
- **自分用の表示名を付ける**　Android 版では友だちのプロフィール、Windows デスクトップ版ではチャットの詳細から変更します。自分だけに表示され、消去すると元のニックネームに戻ります。
- **下書きの続きを書く**　個別チャットやグループで入力を止めると、テキストの下書きが自分のアカウントに同期されます。Android 版、Windows デスクトップ版、CLI で続きを書けます。未送信の画像、音声、動画はその端末にのみ残ります。
- **プロフィール画像を表示・変更する**　サイドメニューの自分の画像、または個別チャット上部にある相手の画像をタップしてプロフィールを開きます。画像をタップすると拡大表示され、ピンチやドラッグで操作できます。自分の画像の横にあるカメラをタップすると、撮影した写真やギャラリーの画像を切り抜き、仕上がりを確認して保存できます。
- **QR コードを共有する**　個人用コードには初期設定で ID が入ります。メールアドレスに切り替えると、読み取った人にアドレスが表示されます。個人またはグループのコードを開いて「ギャラリーに保存」をタップすると、画像が `Pictures/Ripple` に保存されます。

### チャットを削除する前に

通常の削除では自分の一覧からチャットが消え、自分の下書きが削除されます。チャットを開き直すと履歴を確認できます。メッセージのある個別チャットだけを選択した場合は「相手の履歴も削除する」を選べます。

**この項目を選んで確定すると、確認画面を開いた時点の履歴が双方からすべて削除されます。相手が送ったメッセージも対象です。** その後に届いたメッセージ、相手の下書き、友だち関係は残ります。グループが含まれる場合はこの項目を選べません。

メッセージを個別に送信取り消しできるのは自分が送ったものだけです。削除や送信取り消しをしても、相手が別に保存したファイルやスクリーンショットは消えません。詳しくは[チャット、下書き、Bot](Docs/Dialogs.md) と[メッセージの処理](Docs/Message.md)をご覧ください。

## 開発とセルフホスティング

まず[引き継ぎ資料](Docs/Handoff.md)と[プロジェクトの規約](AGENTS.md)をご覧ください。技術資料の多くは簡体字中国語で書かれています。

全クライアントで[友だちとの個別テキストメッセージ](Docs/PrivateChats.md)を常にエンドツーエンドで暗号化します。ネイティブアプリは個別チャットの添付ファイルや同期する下書きも暗号化します。サーバーには暗号文を保存します。新しい端末で最初に復号できるのは鍵の登録後に受信したメッセージだけです。両端末でコードを照合し、別の端末から承認を受けると、その端末が復号でき、現在も閲覧権限のある過去のメッセージも読めます。グループチャット、Bot のメッセージ、通話記録、配信メタデータはサーバーが処理します。

[グループ所有者による情報編集、参加承認、既読人数の集計](Docs/Groups.md)や[入力中、録音・録画中、Bot の思考中の表示](Docs/Protocol.md#私聊动态)に対応しています。Android では OS が許可している場合に[バックグラウンドでの着信とメッセージ通知](Docs/Calls.md#android-后台接收)を受け取れます。今後は @メンションやグループのメッセージごとの既読者一覧を予定しています。

### 配布物とソースコード

`Builds/` には MD3 版の Android APK、Windows と Linux のデスクトップ版と CLI、[Windows 用サーバー](Builds/Windows/ripple-server.exe)があります。自分で運用する場合は、[データベースの初期設定](Docs/Database.md#初始化与启动)に従い、空のデータベースで [Layer 1 のテーブル作成スクリプト](Server/migrations/mysql/0001_layer1.sql)を実行してください。MD2 版は `dev_m2` ブランチに残しています。

クローンしたファイルが数行のポインターだけの場合は [Git LFS](https://git-lfs.com/) をインストールし、リポジトリのルートで `git lfs pull --include="Builds/**"` を実行してください。

Web 版を公開するには、静的ファイルを HTTPS で配信し、同一オリジンの `/ripple/web/rpc` へのアップグレード要求をリバースプロキシからローカルの Ripple サーバーへ TLS で転送します。公式サイトでは TCP ポート 7444 を共用しています。[ブラウザー接続](Docs/Protocol.md#浏览器连接)をご覧ください。

Windows x64 で初めて Android プロジェクトを開く前に、リポジトリのルートで次のコマンドを実行して [SQLite のソースコード](Client_Android/lib_core/README.md#原生依赖快速恢复)を復元します。Rust が JNI 関数を直接公開し、公式の SQLite の C ソースを静的リンクします。自前のライブラリは ABI ごとに `libripple.so` を 1 つだけ生成し、CameraX のライブラリは別に保持します。ユニバーサル APK には armeabi-v7a、arm64-v8a、x86、x86_64 が含まれます。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

ソースからビルドした後は [launch_client_email.cmd](launch_client_email.cmd) と [launch_server.cmd](launch_server.cmd) でクライアントとサーバーを起動できます。単体配布版の `Ripple.exe` はリポジトリの `ripple-email.exe` に相当します。使用中のポートと公開履歴は[デプロイ記録](Docs/Deployment.md)をご覧ください。

## リポジトリの構成

| ディレクトリ | 内容 |
| --- | --- |
| [Language](Language/README.md) | 独自の RL コンパイラ、バイナリランタイム、サンプル |
| [Protocol](Protocol/) | RL の定義、共通の Rust フレームコーデック、TLS、相互運用テスト |
| [Server](Server/) | Rust/Tokio サーバー、メール認証、メッセージとセッションの同期、Bot、MySQL 8.4 による永続化 |
| [Client_Core](Client_Core/) | Android、両デスクトップ版、両 CLI が共用する Rust 通信コア |
| [Client_Android](Client_Android/) | Android 7.0 以降、Material Design 3、MVP、Kotlin レイアウト、Java/JNI ブリッジ |
| [Client_CLI](Client_CLI/) | Rust の CLI。接続確認の `probe`、メールアカウント用の `login`、単体配布用の `ripple-email` |
| [Client_Linux](Client_Linux/) | Linux x86_64 向け [GTK デスクトップ版](Client_Linux/desktop/)と Client_CLI のソースを共用するターミナル版 |
| [Client_Windows](Client_Windows/) | Win32、Direct2D、DirectWrite、OS 標準の入力欄を使った Rust ネイティブデスクトップ版 |
| [Client_Web](Client_Web/) | HTTPS ページ、WSS 接続、ブラウザー用 RL コーデック、個別チャットのテキスト暗号化 |
| [Builds](Builds/) | Git LFS 管理の Android 4 アーキテクチャ別 APK とユニバーサル APK、Windows デスクトップ版・CLI・サーバー、Linux デスクトップ版と CLI のアーカイブ |
| [Website](Website/) | Roy Space、Ripple 公式サイト、[配布ファイルの公開手順](Docs/Website.md) |
| [Docs](Docs/) | 引き継ぎ、設計、受け入れ基準、製品仕様の決定事項 |

[設計と受け入れ基準](Docs/Design.md) · [アーキテクチャ](Docs/Architecture.md) · [プロトコル](Docs/Protocol.md) · [メッセージ](Docs/Message.md) · [同期](Docs/Synchronization.md) · [セキュリティ](Docs/Security.md) · [データベース](Docs/Database.md) · [Android](Docs/Android.md)

## 参考にしたプロジェクトと謝辞

プロトコル設計では [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) を参考にしました。特に、2 つのユーザー ID から一意に個別チャットの ID を決める方法に感謝します。通信プロトコル、メッセージ単位の既読通知、同期処理は Ripple 独自の仕様です。

Android の操作は [Reader](https://github.com/iqosjay/Reader)、QR コードの読み取り画面は [MFA](https://github.com/iqosjay/MFA) を参考にしました。メッセージ入力、長押し操作、既読マークは [Telegram Android の ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java) を参考にしています。Android 版と Windows デスクトップ版は同プロジェクトの静止画絵文字と Unicode 対応表を共用しています。出典、ライセンス、再配布時の注意点は[オフライン絵文字](Docs/Emoji.md)をご覧ください。

## ライセンス

Copyright © 2026 Roy (iqosjay)

Ripple 独自のコードは [GNU General Public License v3.0](LICENSE)（SPDX `GPL-3.0-only`）で公開しています。第三者のコンポーネントと素材にはそれぞれのライセンスと著作権表示が適用されます。

Android プロジェクトには Apache-2.0 の [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0) が含まれます。配布元のスクリプト内の表示と Wrapper JAR 内のライセンス文を残してください。

Android の Debug 版と Release 版は [Reader の公開署名キーストア](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)を共用しています。誰でも同じ鍵で署名できるため、信頼できる配布元から APK を入手してください。詳しくは[署名について](Docs/Android.md)をご覧ください。
