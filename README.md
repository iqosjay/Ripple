# Ripple

**English** · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

Ripple is a self-hostable messenger with private chats, groups and per-message read receipts. Five native clients connect to the Rust server over TCP with TLS. The web client connects to the same service over WSS. All six use binary RPCs defined in [Ripple Language](Language/README.md).

[Website](https://www.stupidxp.icu/ripple/) · [Download](https://www.stupidxp.icu/ripple/#downloads) · [Open Ripple Web](https://www.stupidxp.icu/ripple/web/) · [Roy Space](https://www.stupidxp.icu/)

> This source tree uses a new [RL Layer 1](Docs/Protocol.md) across all six clients and the server. It cannot connect to the previous service. After the service reset, update your apps and register again. Previous accounts and chat history won’t carry over. Check the [deployment log](Docs/Deployment.md) for availability.

## Getting started

| Platform | Install and launch |
| --- | --- |
| Android 7.0 or later | If you’re unsure which package to choose, download the [universal APK](Builds/Android/Ripple.apk). Smaller builds are available for [arm64-v8a](Builds/Android/Ripple-arm64-v8a.apk), [armeabi-v7a](Builds/Android/Ripple-armeabi-v7a.apk), [x86_64](Builds/Android/Ripple-x86_64.apk) and [x86](Builds/Android/Ripple-x86.apk). |
| Windows desktop (x64) | Extract [RippleDesktop.zip](Builds/Windows/RippleDesktop.zip) and run `RippleDesktop.exe`. You can stay signed in on your phone and in the CLI. See the [desktop guide](Client_Windows/README.md). |
| Ubuntu desktop (x86_64) | Extract the [Linux desktop package](Builds/Linux/Ripple-Desktop-Linux-x86_64.tar.gz), open `Ripple-Desktop` and run `./ripple-desktop`. WSLg is supported. You’ll need Python 3, PyGObject and GTK 4.8 or later. See the [installation guide](Client_Linux/desktop/README.md). |
| Windows CLI (x64) | Run [ripple-email.exe](Builds/Windows/ripple-email.exe). Press R to register, F3 to select a contact, Enter to start chatting and F1 for shortcuts. |
| Linux CLI (x86_64) | Extract the [Linux CLI package](Builds/Linux/Ripple-CLI-Linux-x86_64.tar.gz), open `Ripple-CLI` and run `./ripple-email`. It works in a plain terminal or WSL. See the [CLI guide](Client_Linux/README.md). |
| [Web](Client_Web/) | [Open Ripple Web](https://www.stupidxp.icu/ripple/web/) from the [website](https://www.stupidxp.icu/ripple/) and sign in with an existing email address and password. You can browse chats, exchange encrypted texts with friends, post in groups you’ve joined and talk to Ripple Bot. The UI shows unread counts, read receipts, typing indicators and the Bot’s thinking status. |
| Self-hosting | Follow the [connection guide](Docs/Connection.md) to configure MySQL, TLS and email delivery, then start the [Rust server](Server/README.md). Review the [storage requirements](Docs/Database.md) before switching to RL for the first time. |

In the [Windows and Linux CLI](Client_CLI/README.md#语言与个人资料), press F7 to change languages or F4 to edit your profile. Use the arrow keys to move the avatar crop and `+` or `-` to zoom. Android formats AI replies from Ripple Bot and leaves ordinary messages as written. The Help Center explains why [some messages may be unreadable](Docs/PrivateChats.md) after a device change or a new sign-in.

### Accounts and devices

The official native builds connect to the public service by default and include its public CA certificate. Verify your email with a code when you register, then sign in with your email address and password. Before using the web client, register, add friends or join groups in a native client. Use the native apps for attachments, calls, password resets and synced drafts.

You can sign in on all six platforms at once. Each platform keeps one session. Signing in again on the same platform replaces its previous session. All browsers share one web session slot.

The **Notification center** brings together friend requests, group join requests and device security alerts. To [sync encrypted history](Docs/PrivateChats.md#可信设备同步), open **Devices and security** on the new device. On a device that can still read the messages, open the request in the notification center. Approve it only if the security codes on both screens match. In the CLI, press [F8, then D](Client_CLI/README.md#通知中心与历史授权). **Before switching devices, make sure another platform can still read the history you want to keep.**

Choose [Reset password](Docs/Email.md#重设密码) on the Android or Windows desktop sign-in screen, or press F in the CLI sign-in menu. A reset revokes every session. You’ll need to sign in again on each device, and the old sessions can no longer authorize history sync. Ripple has no offline backup or recovery key.

### Send your first message

**One account is enough to try Ripple.** Open **Ripple Bot** in Contacts and send `/echo Hello`. If the server has [Zhipu AI](Server/bot/README.md) configured, read the notice and send `/agree` to chat in plain text. Zhipu receives your current message and up to six recent successful exchanges. Use `/reset` to clear the context or `/stop` to turn off AI. The bot only echoes images, voice messages and videos.

With two accounts, find the other person by user ID or full email address and send a friend request. Once they accept, open a private chat. Check unread counts in the chat list and read receipts on individual messages. On your phone, choose a photo or record a voice or round video message. In the CLI, press Ctrl+O to select a file or F6 to preview an attachment.

In a private chat with a friend, **Accepted** means the server has saved the encrypted request in its queue. **Sent** means it has added the message to the conversation. After a disconnect, Ripple [checks the original request](Docs/MessageDelivery.md) and catches up on messages, receipts and deletions. You can leave the original message in place while it reconnects.

## Everyday tasks on Android

- **Manage chats.** Long-press a chat to select it, then select others to pin, mute, archive or delete them together. Tap the × in the upper left or press Back to exit selection mode. Swipe right on the home screen to open the drawer.
- **Find archived chats.** Swipe left on a chat to archive it. The archive is hidden by default. Pull down at the top of the chat list until the hint changes color, release and tap **Archived chats**. Swipe left on an archived chat to restore it.
- **Call a friend.** Android in the foreground and Windows desktop support [one-to-one voice and video calls](Docs/Calls.md). Ripple tries a direct connection first. You can host your own STUN/TURN service. Check that its listening and relay ports are reachable from the internet before using the relay.
- **Search messages.** Search cached message text from the home screen and tap a result to jump to it. Ripple refreshes history in the background at startup. Cached text is searchable offline. Signing out clears this device’s local history, drafts and outbox.
- **Send group media.** Send photos, voice messages and round video messages on Android, or select media files on Windows desktop. If you leave and rejoin a group, messages and attachments sent while you were away remain hidden.
- **Preview media on desktop.** Click a photo, voice message or video to view or play it in Ripple. Preview files before sending. Voice bubbles show the duration in seconds.
- **Write a public bio.** Edit up to 140 characters in your profile. Leave it blank to clear it. Anyone signed in can see it. It appears on the second line of your contact entry.
- **Set a private contact name.** Edit it in a friend’s Android profile or the chat details on Windows desktop. Only you can see it. Clear it to show their nickname again.
- **Resume a draft.** When you pause typing in a private or group chat, the text syncs to your account. Continue on Android, Windows desktop or the CLI. Unsent photos, voice messages and videos stay on the current device.
- **View or change an avatar.** Tap your avatar in the drawer or your friend’s avatar in the private chat header to open a profile. Tap the profile picture to enlarge it, then pinch to zoom or drag to pan. Tap the camera next to your own avatar to take or pick a photo, crop it and review it before saving.
- **Share a QR code.** Your personal code uses your ID by default. Switching to the email code reveals your address to anyone who scans it. Open a personal or group code and tap **Save to gallery** to save it in `Pictures/Ripple`.

### Before you delete a chat

By default, deleting a chat hides it from your list and clears your draft. You can reopen it to see the history. If every selected chat is a private chat with messages, you can choose **Also delete for the other person**.

**If you confirm, both people lose the entire chat history up to the moment the dialog opened, including messages the other person sent.** Later messages, the other person’s draft and your friendship remain intact. This option is unavailable for groups or mixed selections.

You can only unsend individual messages you sent. Deleting or unsending cannot remove saved files or screenshots from someone else’s device. See [chats, drafts and bots](Docs/Dialogs.md) and [message behavior](Docs/Message.md).

## Development and self-hosting

Start with the [handoff notes](Docs/Handoff.md) and [project guidelines](AGENTS.md). Most technical guides are in Simplified Chinese.

Every client uses end-to-end encryption for [private texts between people](Docs/PrivateChats.md). Native apps also encrypt private attachments and synced drafts. The server stores ciphertext. A new device can initially decrypt only messages sent after it registered its key. A trusted device can authorize access to older messages it can still read once you verify the security codes. The server processes group chats, bot messages, call records and delivery metadata.

Ripple supports [group profile editing by owners, join approvals and read counts](Docs/Groups.md), along with [typing, recording and bot thinking indicators](Docs/Protocol.md#私聊动态). Android supports [incoming calls and message alerts in the background](Docs/Calls.md#android-后台接收) when the system permits. Planned features include @mentions and a list of readers for each group message.

### Packages and source code

`Builds/` contains the Material Design 3 Android packages, Windows and Linux desktop and CLI builds, and the [Windows server](Builds/Windows/ripple-server.exe). For a new server, follow the [database setup guide](Docs/Database.md#初始化与启动) and run the [Layer 1 schema](Server/migrations/mysql/0001_layer1.sql) against an empty database. The MD2 version remains on `dev_m2`.

If cloned packages are short text pointers, install [Git LFS](https://git-lfs.com/) and run `git lfs pull --include="Builds/**"` from the repository root.

To host the web client, serve the static files over HTTPS. Configure the reverse proxy to forward same-origin upgrade requests for `/ripple/web/rpc` over TLS to the local Ripple server. The public deployment shares TCP port 7444. See [browser connections](Docs/Protocol.md#浏览器连接).

On Windows x64, run the following command from the repository root to restore the [SQLite source](Client_Android/lib_core/README.md#原生依赖快速恢复) before first opening the Android project. Rust exports JNI functions directly and links SQLite statically. Each ABI has one Ripple library, `libripple.so`. CameraX keeps its own libraries. The universal APK includes armeabi-v7a, arm64-v8a, x86 and x86_64.

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

After building from source, use [launch_client_email.cmd](launch_client_email.cmd) and [launch_server.cmd](launch_server.cmd) to start the client and server. The standalone Windows CLI package distributes `ripple-email.exe` as `Ripple.exe`. See the [deployment log](Docs/Deployment.md) for current ports and releases.

## Repository guide

| Directory | Contents |
| --- | --- |
| [Language](Language/README.md) | RL compiler, binary runtime and examples |
| [Protocol](Protocol/) | RL definitions, shared Rust frame codec, TLS and interoperability checks |
| [Server](Server/) | Rust/Tokio server, email authentication, message and session sync, bots and MySQL 8.4 storage |
| [Client_Core](Client_Core/) | Rust networking core shared by Android, both desktop apps and both CLIs |
| [Client_Android](Client_Android/) | Android 7.0+, Material Design 3, MVP, Kotlin layouts and Java/JNI bridge |
| [Client_CLI](Client_CLI/) | Rust terminal client with `probe` for connectivity checks, `login` for email accounts and `ripple-email` for standalone distribution |
| [Client_Linux](Client_Linux/) | Linux x86_64 [GTK desktop app](Client_Linux/desktop/) and terminal packages built from Client_CLI |
| [Client_Windows](Client_Windows/) | Native Rust desktop app using Win32, Direct2D, DirectWrite and system text controls |
| [Client_Web](Client_Web/) | HTTPS pages, WSS transport, browser RL codec and private text encryption |
| [Builds](Builds/) | Git LFS packages for four Android ABIs and the universal APK, Windows desktop, CLI and server binaries, and Linux desktop and CLI archives |
| [Website](Website/) | Roy Space, the Ripple website and [publishing instructions](Docs/Website.md) |
| [Docs](Docs/) | Handoff notes, design, acceptance criteria and product decisions |

[Design and acceptance](Docs/Design.md) · [Architecture](Docs/Architecture.md) · [Protocol](Docs/Protocol.md) · [Messages](Docs/Message.md) · [Sync](Docs/Synchronization.md) · [Security](Docs/Security.md) · [Database](Docs/Database.md) · [Android](Docs/Android.md)

## Design references and acknowledgments

Thanks to [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) for the protocol design reference, especially the idea of deriving a stable private chat ID from two user IDs. Ripple defines its own protocol, per-message receipts and sync logic.

The Android interactions draw on [Reader](https://github.com/iqosjay/Reader), and the QR scanner draws on [MFA](https://github.com/iqosjay/MFA). [Telegram Android’s ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java) inspired the composer, long-press actions and read indicators. Android and Windows desktop share Telegram’s static emoji assets and Unicode mappings. See [offline emoji](Docs/Emoji.md) for sources, licenses and distribution considerations.

## License

Copyright © 2026 Roy (iqosjay)

Ripple’s original code is licensed under the [GNU General Public License v3.0](LICENSE) (SPDX `GPL-3.0-only`). Third-party components and assets retain their respective licenses and copyright notices.

The Android project includes [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0) under Apache-2.0. Keep the upstream script notices and the license text in the Wrapper JAR.

Android Debug and Release builds use [Reader’s public signing keystore](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks). Anyone can sign a build with that identity. Download APKs only from trusted sources. See the [signing notes](Docs/Android.md).
