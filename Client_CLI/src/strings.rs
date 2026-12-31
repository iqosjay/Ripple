//! Each row follows Android's language order: English, simplified and traditional Chinese, Japanese and Korean.
//! The fallback column preserves the existing redirected command interface.
macro_rules! label {
    ($id:ident, $fallback:literal, $en:literal, $cn:literal, $tw:literal, $ja:literal, $ko:literal $(,)?) => {
        pub(crate) fn $id() -> &'static str {
            [$en, $cn, $tw, $ja, $ko][crate::language::column($fallback)]
        }
    };
}
label!(
    system,
    1,
    "Follow system",
    "跟随系统",
    "跟隨系統",
    "システム設定に従う",
    "시스템 설정 따르기"
);
label!(settings, 1, "Settings", "设置", "設定", "設定", "설정");
label!(
    notifications,
    0,
    "Notifications",
    "通知中心",
    "通知中心",
    "通知センター",
    "알림 센터"
);
label!(
    security,
    0,
    "Security",
    "安全",
    "安全",
    "セキュリティ",
    "보안"
);
label!(
    devices,
    0,
    "Devices",
    "设备与安全",
    "裝置與安全",
    "端末とセキュリティ",
    "기기 및 보안"
);
label!(
    this_device,
    0,
    "This device",
    "当前设备",
    "目前裝置",
    "この端末",
    "이 기기"
);
label!(
    history_request,
    0,
    "Request chat history",
    "请求同步聊天记录",
    "請求同步聊天記錄",
    "履歴の同期をリクエスト",
    "채팅 기록 동기화 요청"
);
label!(
    history_in,
    0,
    "Wants your encrypted history",
    "请求读取加密私聊记录",
    "請求讀取加密私聊記錄",
    "暗号化履歴の共有依頼",
    "암호화된 기록 공유 요청"
);
label!(
    history_wait,
    0,
    "Waiting for approval",
    "等待另一台设备确认",
    "等待另一台裝置確認",
    "別の端末での承認待ち",
    "다른 기기 승인 대기 중"
);
label!(
    history_check,
    0,
    "Compare these codes on both screens.",
    "请核对两台设备上的安全码",
    "請核對兩台裝置上的安全碼",
    "両方の端末でコードを確認",
    "두 기기의 코드를 확인하세요"
);
label!(
    history_warn,
    0,
    "Allow only if both match. Shares readable private chats and attachments.",
    "仅在完全一致时授权。对方设备将能读取这里可解密的私聊与附件。",
    "僅在完全一致時授權。對方裝置將能讀取此處可解密的私聊與附件。",
    "一致する場合にのみ許可。読み取れる個人チャットと添付ファイルを共有します。",
    "일치할 때만 허용하세요. 읽을 수 있는 개인 채팅과 첨부 파일이 공유됩니다."
);
label!(
    history_shared,
    0,
    "Stopping now will not revoke access to messages already shared.",
    "停止同步后，已授权的消息仍可在另一台设备上查看。",
    "停止同步後，已授權的訊息仍可在另一台裝置上查看。",
    "同期を停止しても共有済みのメッセージは引き続き閲覧できます。",
    "동기화를 중지해도 이미 공유한 메시지는 계속 볼 수 있습니다."
);
label!(
    history_none,
    0,
    "No other device. Lost keys cannot be recovered.",
    "暂无其他设备。旧密钥已丢失时无法恢复。",
    "暫無其他裝置。舊金鑰已遺失時無法恢復。",
    "他の端末がありません。紛失した鍵は復元できません。",
    "다른 기기 없음. 분실한 키는 복원할 수 없습니다."
);
label!(
    history_transfer,
    0,
    "Syncing",
    "正在同步",
    "正在同步",
    "同期中",
    "동기화 중"
);
label!(
    history_done,
    0,
    "Messages synced",
    "已同步消息",
    "已同步訊息",
    "同期したメッセージ",
    "동기화된 메시지"
);
label!(
    history_declined,
    0,
    "Declined / cancelled",
    "已拒绝或取消",
    "已拒絕或取消",
    "拒否または取消済み",
    "거절 또는 취소됨"
);
label!(
    history_expired,
    0,
    "Expired",
    "请求已失效",
    "請求已失效",
    "期限切れ",
    "만료됨"
);
label!(
    history_stop,
    0,
    "N Cancel request",
    "N 取消同步",
    "N 取消同步",
    "N 同期を取消",
    "N 동기화 취소"
);
label!(
    history_failure,
    0,
    "Request changed. Refresh and retry.",
    "请求已变化，请刷新重试",
    "請求已變更，請重新整理後重試",
    "状態が変わりました。更新してください",
    "요청이 변경되었습니다. 새로 고치세요"
);
label!(
    new_login,
    0,
    "New sign-in",
    "新设备登录",
    "新裝置登入",
    "新規ログイン",
    "새 로그인"
);
label!(
    group_application,
    0,
    "Join request",
    "入群申请",
    "入群申請",
    "参加申請",
    "가입 신청"
);
label!(
    no_notifications,
    0,
    "No notifications",
    "暂无通知",
    "暫無通知",
    "通知はありません",
    "알림 없음"
);
label!(all_events, 0, "All", "全部", "全部", "すべて", "전체");
label!(friends_tab, 0, "Friends", "好友", "好友", "友だち", "친구");
label!(
    review_keys,
    0,
    "Y Allow   N Decline   Esc Back",
    "Y 同意   N 拒绝   Esc 返回",
    "Y 同意   N 拒絕   Esc 返回",
    "Y 許可  N 拒否  Esc 戻る",
    "Y 허용  N 거절  Esc 뒤로"
);
label!(
    center_keys,
    0,
    "←→ Filter  ↑↓ Select  Enter View  Esc",
    "←→ 分类  ↑↓ 选择  Enter 查看  Esc 返回",
    "←→ 分類  ↑↓ 選擇  Enter 查看  Esc 返回",
    "←→ 分類  ↑↓ 選択  Enter 詳細  Esc 戻る",
    "←→ 필터  ↑↓ 선택  Enter 보기  Esc 뒤로"
);
label!(
    accepted_label,
    0,
    "Accepted",
    "已同意",
    "已同意",
    "承認済み",
    "승인됨"
);
label!(
    declined_label,
    0,
    "Declined",
    "已拒绝",
    "已拒絕",
    "拒否済み",
    "거절됨"
);
label!(
    sync_short,
    0,
    "Sync history",
    "同步记录",
    "同步記錄",
    "履歴同期",
    "기록 동기화"
);
label!(
    verified_action,
    0,
    "Allow sync",
    "允许同步",
    "允許同步",
    "同期を許可",
    "동기화 허용"
);
label!(decline_action, 0, "Decline", "拒绝", "拒絕", "拒否", "거절");
label!(accept_action, 0, "Accept", "同意", "同意", "承認", "승인");
label!(
    send_chat,
    0,
    "Message",
    "发送消息",
    "傳送訊息",
    "メッセージ",
    "메시지 보내기"
);
label!(alerts_short, 0, "Alerts", "通知", "通知", "通知", "알림");
label!(language, 1, "Language", "语言", "語言", "言語", "언어");
label!(
    select_language,
    1,
    "↑↓ Select   Enter Apply   Esc Back",
    "↑↓ 选择   Enter 应用   Esc 返回",
    "↑↓ 選擇   Enter 套用   Esc 返回",
    "↑↓ 選択   Enter 適用   Esc 戻る",
    "↑↓ 선택   Enter 적용   Esc 뒤로"
);
label!(
    save_language_failed,
    1,
    "Could not save the language",
    "无法保存语言设置",
    "無法儲存語言設定",
    "言語設定を保存できません",
    "언어를 저장할 수 없습니다"
);
label!(
    profile,
    1,
    "My profile",
    "我的资料",
    "我的資料",
    "プロフィール",
    "내 프로필"
);
label!(
    nickname,
    1,
    "Nickname",
    "昵称",
    "暱稱",
    "ニックネーム",
    "닉네임"
);
label!(bio, 1, "Bio", "个签", "個人簡介", "自己紹介", "자기소개");
label!(gender, 1, "Gender", "性别", "性別", "性別", "성별");
label!(
    avatar,
    1,
    "Profile photo",
    "头像",
    "頭像",
    "プロフィール画像",
    "프로필 사진"
);
label!(
    change_avatar,
    1,
    "Choose & crop",
    "选择并裁剪",
    "選取並裁剪",
    "選択して切り抜く",
    "선택 및 자르기"
);
label!(email, 1, "Email", "邮箱", "電子郵件", "メール", "이메일");
label!(unset, 1, "Not set", "未设置", "未設定", "未設定", "미설정");
label!(
    select_field,
    1,
    "↑↓ Select   Enter Edit   Esc Back",
    "↑↓ 选择   Enter 修改   Esc 返回",
    "↑↓ 選擇   Enter 編輯   Esc 返回",
    "↑↓ 選択   Enter 編集   Esc 戻る",
    "↑↓ 선택   Enter 편집   Esc 뒤로"
);
label!(edit, 1, "Edit", "修改", "編輯", "編集", "편집");
label!(
    public,
    1,
    "Visible to everyone",
    "所有人可见",
    "所有人可見",
    "全員に公開",
    "전체 공개"
);
label!(
    save,
    1,
    "Enter Save   Esc Cancel",
    "Enter 保存   Esc 取消",
    "Enter 儲存   Esc 取消",
    "Enter 保存   Esc キャンセル",
    "Enter 저장   Esc 취소"
);
label!(
    clear,
    1,
    "Ctrl+U Clear",
    "Ctrl+U 清空",
    "Ctrl+U 清空",
    "Ctrl+U 消去",
    "Ctrl+U 지우기"
);
label!(
    name_error,
    1,
    "Use 1–32 characters",
    "昵称需要 1–32 个字符",
    "暱稱需要 1–32 個字元",
    "1～32 文字で入力してください",
    "닉네임은 1~32자로 입력하세요"
);
label!(
    too_long,
    1,
    "Too many characters",
    "字符数超出限制",
    "字元數超過限制",
    "文字数の上限を超えました",
    "글자 수를 초과했습니다"
);
label!(
    single_line,
    1,
    "Use one line of plain text",
    "请输入单行纯文本",
    "請輸入單行純文字",
    "1 行のテキストのみ入力できます",
    "일반 텍스트 한 줄만 입력하세요"
);
label!(
    saved,
    1,
    "Profile updated",
    "资料已更新",
    "資料已更新",
    "プロフィールを更新しました",
    "프로필을 업데이트했습니다"
);
label!(
    file_path,
    1,
    "Photo path",
    "图片路径",
    "圖片路徑",
    "画像のパス",
    "사진 경로"
);
label!(
    open_photo,
    1,
    "Enter Open   Esc Cancel",
    "Enter 打开   Esc 取消",
    "Enter 開啟   Esc 取消",
    "Enter 開く   Esc キャンセル",
    "Enter 열기   Esc 취소"
);
#[cfg(windows)]
label!(
    browse,
    1,
    "F6 Browse",
    "F6 选择文件",
    "F6 選擇檔案",
    "F6 参照",
    "F6 찾아보기"
);
label!(
    crop,
    1,
    "Crop photo",
    "裁剪头像",
    "裁剪頭像",
    "画像を切り抜く",
    "사진 자르기"
);
label!(
    move_crop,
    1,
    "←↑↓→ Move   +/− Zoom   R Reset",
    "←↑↓→ 移动   +/− 缩放   R 复位",
    "←↑↓→ 移動   +/− 縮放   R 重設",
    "←↑↓→ 移動   +/− 拡縮   R 戻す",
    "←↑↓→ 이동   +/− 확대·축소   R 초기화"
);
label!(
    crop_confirm,
    1,
    "Enter Upload   Esc Cancel",
    "Enter 上传   Esc 取消",
    "Enter 上傳   Esc 取消",
    "Enter アップロード   Esc 中止",
    "Enter 업로드   Esc 취소"
);
label!(
    uploading,
    1,
    "Uploading photo…",
    "正在上传头像…",
    "正在上傳頭像…",
    "アップロード中…",
    "사진 업로드 중…"
);
label!(
    wait_photo,
    1,
    "Opening photo…",
    "正在读取图片…",
    "正在讀取圖片…",
    "読み込み中…",
    "사진을 불러오는 중…"
);
label!(
    saving,
    1,
    "Saving…",
    "正在保存…",
    "正在儲存…",
    "保存中…",
    "저장 중…"
);
label!(
    invalid_photo,
    1,
    "Choose a JPEG, PNG or WebP photo",
    "无法读取图片，请选用 JPEG、PNG 或 WebP",
    "請選取 JPEG、PNG 或 WebP 圖片",
    "JPEG・PNG・WebP 画像を選択してください",
    "JPEG, PNG, WebP 사진을 선택하세요"
);
label!(
    jpeg_error,
    1,
    "Could not encode JPEG",
    "JPEG 编码失败",
    "JPEG 編碼失敗",
    "JPEG 変換に失敗しました",
    "JPEG 인코딩 실패"
);
label!(
    photo_too_large,
    1,
    "Photo is too large",
    "编码后的图片过大",
    "編碼後的圖片過大",
    "画像が大きすぎます",
    "사진이 너무 큽니다"
);
label!(
    open_failed,
    1,
    "Could not open file",
    "无法打开本地文件",
    "無法開啟本機檔案",
    "ファイルを開けません",
    "파일을 열 수 없습니다"
);
label!(
    stat_failed,
    1,
    "Cannot read file details",
    "无法读取文件信息",
    "無法讀取檔案資訊",
    "ファイル情報を取得できません",
    "파일 정보를 읽을 수 없습니다"
);
label!(
    file_limit,
    1,
    "Select a nonempty file up to 16 MiB",
    "请选择不超过 16 MiB 的非空文件",
    "請選取不超過 16 MiB 的非空檔案",
    "空でない 16 MiB 以下のファイルを選択",
    "16 MiB 이하의 비어 있지 않은 파일을 선택하세요"
);
label!(
    read_failed,
    1,
    "Could not read file",
    "无法读取文件",
    "無法讀取檔案",
    "ファイルを読み取れません",
    "파일을 읽을 수 없습니다"
);
label!(
    file_changed,
    1,
    "File changed. Try again.",
    "文件已改变，请重试",
    "檔案已變更，請重試",
    "ファイルが変更されました。再試行してください",
    "파일이 변경되었습니다. 다시 시도하세요"
);
label!(
    media_types,
    1,
    "Choose an image, audio or MP4",
    "请选择图片、音频或 MP4 视频",
    "請選取圖片、音訊或 MP4 影片",
    "画像・音声・MP4 を選択してください",
    "사진, 오디오 또는 MP4를 선택하세요"
);
label!(
    audio_error,
    1,
    "Unsupported audio format",
    "音频格式不受支持",
    "不支援此音訊格式",
    "非対応の音声形式です",
    "지원하지 않는 오디오 형식입니다"
);
label!(
    audio_duration,
    1,
    "Cannot read audio duration",
    "无法读取音频时长",
    "無法讀取音訊長度",
    "音声の長さを取得できません",
    "오디오 길이를 읽을 수 없습니다"
);
label!(
    voice_call,
    1,
    "Voice call",
    "语音通话",
    "語音通話",
    "音声通話",
    "음성 통화"
);
label!(
    video_call,
    1,
    "Video call",
    "视频通话",
    "視訊通話",
    "ビデオ通話",
    "영상 통화"
);
label!(call, 1, "Call", "通话", "通話", "通話", "통화");
label!(
    rejected,
    1,
    "Declined",
    "已拒绝",
    "已拒絕",
    "拒否",
    "거절됨"
);
label!(
    cancelled,
    1,
    "Cancelled",
    "已取消",
    "已取消",
    "キャンセル",
    "취소됨"
);
label!(
    missed,
    1,
    "Missed",
    "未接听",
    "未接聽",
    "不在着信",
    "부재중"
);
label!(ended, 1, "Ended", "已结束", "已結束", "終了", "종료됨");
label!(
    too_small,
    1,
    "Resize to at least 41 × 16",
    "请把窗口调至 41 × 16 以上",
    "請調整視窗至 41 × 16 以上",
    "ウィンドウを 41 × 16 以上に拡大",
    "창 크기를 41 × 16 이상으로 조정하세요"
);
label!(
    only_member,
    1,
    "Select a friend or a group you joined",
    "仅可向好友或已加入的群聊发送消息",
    "只能傳訊息給好友或已加入的群組",
    "友だちか参加中のグループを選択してください",
    "친구 또는 참여 중인 그룹을 선택하세요"
);
label!(photo, 1, "Photo", "图片", "圖片", "画像", "사진");
label!(video, 1, "Video", "视频", "影片", "動画", "동영상");
label!(audio, 1, "Audio", "音频", "音訊", "音声", "오디오");
label!(
    choose_chat,
    1,
    "Select a friend or group first",
    "请先选择好友或群聊",
    "請先選取好友或群組",
    "友だちかグループを選択してください",
    "친구나 그룹을 먼저 선택하세요"
);
label!(
    message_limit,
    1,
    "Enter a message up to 4096 UTF-8 bytes",
    "请输入有效消息，最多 4096 个 UTF-8 字节",
    "請輸入有效訊息，最多 4096 個 UTF-8 位元組",
    "メッセージは UTF-8 で 4096 バイトまでです",
    "메시지는 UTF-8 기준 최대 4096바이트입니다"
);
label!(
    choose_friend,
    1,
    "Select a friend first",
    "请先选择一位好友",
    "請先選取好友",
    "友だちを選択してください",
    "친구를 먼저 선택하세요"
);
label!(
    no_device,
    1,
    "No device can receive encrypted messages yet. Try later.",
    "对方暂无可接收加密消息的设备，请稍后重试",
    "對方暫無可接收加密訊息的裝置，請稍後再試",
    "相手に暗号化メッセージを受信できる端末がありません",
    "상대방에게 암호화 메시지를 수신할 기기가 없습니다"
);
label!(
    no_attachment,
    1,
    "No attachment in this message",
    "当前消息没有可用的附件",
    "這則訊息沒有可用的附件",
    "このメッセージに添付ファイルはありません",
    "이 메시지에 첨부 파일이 없습니다"
);
label!(
    decrypt_failed,
    1,
    "Cannot decrypt this file on this device",
    "此设备无法解密该附件",
    "此裝置無法解密附件",
    "この端末では復号できません",
    "이 기기에서 첨부 파일을 복호화할 수 없습니다"
);
label!(
    integrity_failed,
    1,
    "File integrity check failed",
    "附件完整性校验失败",
    "附件完整性驗證失敗",
    "整合性チェックに失敗しました",
    "첨부 파일 무결성 검사 실패"
);
label!(
    file_saved,
    1,
    "Attachment saved",
    "附件已保存",
    "附件已儲存",
    "保存しました",
    "첨부 파일 저장됨"
);
label!(
    download_failed,
    1,
    "Download failed",
    "无法下载附件",
    "無法下載附件",
    "ダウンロードできません",
    "첨부 파일을 다운로드할 수 없습니다"
);
label!(
    save_failed,
    1,
    "Save failed",
    "无法保存附件",
    "無法儲存附件",
    "保存できません",
    "첨부 파일을 저장할 수 없습니다"
);
label!(
    no_bio,
    1,
    "No bio yet",
    "这家伙很懒，什么东西都没有留下~",
    "這傢伙很懶，什麼東西都沒有留下～",
    "自己紹介はまだありません",
    "아직 자기소개가 없습니다"
);
label!(
    not_found,
    1,
    "User or request not found",
    "找不到该用户或申请",
    "找不到該使用者或申請",
    "ユーザーまたは申請が見つかりません",
    "사용자 또는 요청을 찾지 못했습니다"
);
label!(
    resolved,
    1,
    "Already handled on another device",
    "该申请已在其他设备上处理",
    "已在其他裝置上處理此申請",
    "別の端末で処理済みです",
    "다른 기기에서 이미 처리했습니다"
);
label!(
    duplicate,
    1,
    "Already friends or request pending",
    "已是联系人或已有待处理申请",
    "已是聯絡人或有待處理的申請",
    "すでに友だちか申請中です",
    "이미 친구이거나 요청 대기 중입니다"
);
label!(
    bad_request,
    1,
    "Invalid user ID or request",
    "用户 ID 或申请无效",
    "使用者 ID 或申請無效",
    "無効なユーザー ID または申請です",
    "잘못된 사용자 ID 또는 요청입니다"
);
label!(
    slow_down,
    1,
    "Too many requests. Try later.",
    "操作过于频繁，请稍后再试",
    "操作過於頻繁，請稍後再試",
    "しばらくしてからお試しください",
    "잠시 후 다시 시도하세요"
);
label!(
    unsupported,
    1,
    "Unsupported by this server",
    "当前服务端尚不支持此操作",
    "目前伺服器不支援此操作",
    "サーバーが未対応です",
    "서버에서 지원하지 않습니다"
);
label!(
    bio_saved,
    1,
    "Bio updated",
    "个签已更新",
    "個人簡介已更新",
    "自己紹介を更新しました",
    "자기소개를 업데이트했습니다"
);
label!(
    gender_saved,
    1,
    "Gender updated",
    "性别已更新",
    "性別已更新",
    "性別を更新しました",
    "성별을 업데이트했습니다"
);
label!(
    cannot_add,
    1,
    "Cannot add yourself or send a duplicate request",
    "不能添加自己或重复申请",
    "不可新增自己或重複申請",
    "自分自身の追加や重複申請はできません",
    "자신을 추가하거나 중복 요청할 수 없습니다"
);
label!(
    no_request,
    1,
    "No matching pending request",
    "没有对应的待处理申请",
    "沒有對應的待處理申請",
    "該当する申請はありません",
    "해당하는 대기 중 요청이 없습니다"
);
label!(
    typing,
    1,
    "Typing…",
    "正在输入…",
    "正在輸入…",
    "入力中…",
    "입력 중…"
);
label!(
    recording,
    1,
    "Recording…",
    "正在录音…",
    "正在錄音…",
    "録音中…",
    "녹음 중…"
);
label!(
    filming,
    1,
    "Recording video…",
    "正在录制视频…",
    "正在錄製影片…",
    "録画中…",
    "동영상 녹화 중…"
);
label!(
    no_files,
    1,
    "No attachments here. Scroll up to load more.",
    "当前已加载的消息中没有附件，可向上滚动加载更早消息",
    "沒有附件，可向上捲動載入更多訊息",
    "添付ファイルはありません。上にスクロールして過去の履歴を表示",
    "첨부 파일이 없습니다. 위로 스크롤해 이전 메시지를 불러오세요"
);
label!(
    unavailable,
    1,
    "Chat no longer available",
    "此会话已不可用",
    "此對話已無法使用",
    "このチャットは利用できません",
    "더 이상 사용할 수 없는 채팅입니다"
);
label!(
    home_title,
    1,
    "Ripple",
    "涟音  /  Ripple",
    "漣音  /  Ripple",
    "Ripple",
    "Ripple"
);
label!(
    select_chat,
    1,
    "Select a chat",
    "选择一个会话",
    "選擇對話",
    "チャットを選択",
    "채팅 선택"
);
label!(
    home_keys,
    1,
    "↑↓ Select   Enter Open   Ctrl+F Find",
    "↑↓ 选择    Enter 打开    Ctrl+F 搜索",
    "↑↓ 選擇    Enter 開啟    Ctrl+F 搜尋",
    "↑↓ 選択   Enter 開く   Ctrl+F 検索",
    "↑↓ 선택   Enter 열기   Ctrl+F 검색"
);
label!(
    home_tabs,
    1,
    "F2 Groups   F3 Contacts   F4 Profile",
    "F2 群聊    F3 联系人    F4 我的资料",
    "F2 群組    F3 聯絡人    F4 我的資料",
    "F2 グループ  F3 連絡先  F4 プロフィール",
    "F2 그룹   F3 연락처   F4 내 프로필"
);
label!(
    home_help,
    1,
    "F1 Help    Tab Focus    F10 Quit",
    "F1 帮助    Tab 切换焦点    F10 退出",
    "F1 說明    Tab 切換焦點    F10 離開",
    "F1 ヘルプ   Tab 切替   F10 終了",
    "F1 도움말   Tab 전환   F10 종료"
);
label!(
    encrypted,
    1,
    "End-to-end encrypted",
    "端到端加密",
    "端對端加密",
    "エンドツーエンド暗号化",
    "종단 간 암호화"
);
label!(
    unencrypted,
    1,
    "No end-to-end encryption",
    "非端到端加密",
    "未使用端對端加密",
    "エンドツーエンド暗号化なし",
    "종단 간 암호화 미사용"
);
label!(group, 1, "Group", "群聊", "群組", "グループ", "그룹");
label!(
    private_chat,
    1,
    "Private chat",
    "好友私聊",
    "好友私訊",
    "個人チャット",
    "개인 채팅"
);
label!(read, 1, "  Read", "  已读", "  已讀", "  既読", "  읽음");
label!(
    waiting_confirmation,
    1,
    "  Awaiting confirmation",
    "  等待确认",
    "  等待確認",
    "  確認待ち",
    "  확인 대기 중"
);
label!(
    accepted_message,
    1,
    "  Accepted",
    "  已受理",
    "  已受理",
    "  受付済み",
    "  접수됨"
);
label!(
    retry_failed,
    1,
    "F9 Restore failed text · Ctrl+O Reattach",
    "F9 恢复发送失败的文字 · Ctrl+O 重选附件",
    "F9 還原傳送失敗的文字 · Ctrl+O 重選附件",
    "F9 送信失敗した文を復元 · Ctrl+O 再添付",
    "F9 실패한 메시지 복원 · Ctrl+O 다시 첨부"
);
label!(
    no_failed_text,
    1,
    "No failed text to restore.",
    "没有发送失败的文字消息",
    "沒有傳送失敗的文字訊息",
    "復元できるメッセージはありません",
    "복원할 메시지가 없습니다"
);
label!(
    send_failed,
    1,
    "  Send failed",
    "  发送失败",
    "  傳送失敗",
    "  送信失敗",
    "  전송 실패"
);
label!(
    sent,
    1,
    "  Sent",
    "  已发送",
    "  已傳送",
    "  送信済み",
    "  전송됨"
);
label!(
    no_messages,
    1,
    "Type a message to start chatting.",
    "还没有消息，输入文字开始聊天。",
    "還沒有訊息，輸入文字開始聊天。",
    "メッセージを入力して会話を始めましょう。",
    "메시지를 입력해 채팅을 시작하세요."
);
label!(me, 1, "Me", "我", "我", "自分", "나");
label!(
    back_chat,
    1,
    "Tab Chat   Enter Open   Ctrl+F Find",
    "Tab 返回聊天    Enter 打开会话    Ctrl+F 搜索",
    "Tab 返回對話   Enter 開啟   Ctrl+F 搜尋",
    "Tab 戻る   Enter 開く   Ctrl+F 検索",
    "Tab 채팅   Enter 열기   Ctrl+F 검색"
);
label!(
    choose_file,
    1,
    "↑↓ File  Enter View  S Save  Esc Back",
    "↑↓ 选择   Enter 预览   S 另存   Esc 返回",
    "↑↓ 選擇  Enter 預覽  S 另存  Esc 返回",
    "↑↓ 選択  Enter 表示  S 保存  Esc 戻る",
    "↑↓ 선택  Enter 보기  S 저장  Esc 뒤로"
);
label!(
    open_file,
    1,
    "↑↓ File   Enter Open   Esc Back",
    "↑↓ 选择附件   Enter 打开   Esc 返回输入",
    "↑↓ 選取附件   Enter 開啟   Esc 返回",
    "↑↓ 選択   Enter 開く   Esc 戻る",
    "↑↓ 선택   Enter 열기   Esc 뒤로"
);
label!(
    send_text,
    1,
    "Enter Send  Ctrl+J New line  Tab Focus",
    "Enter 发送  Ctrl+J 换行  Tab 切换焦点",
    "Enter 傳送  Ctrl+J 換行  Tab 切換焦點",
    "Enter 送信  Ctrl+J 改行  Tab 切替",
    "Enter 전송  Ctrl+J 줄 바꿈  Tab 전환"
);
label!(
    send_short,
    1,
    "Enter Send  Ctrl+O Attach  F6 View",
    "Enter 发送  Ctrl+O 附件  F6 预览",
    "Enter 傳送  Ctrl+O 附件  F6 預覽",
    "Enter 送信  Ctrl+O 添付  F6 表示",
    "Enter 전송  Ctrl+O 첨부  F6 보기"
);
label!(
    send_long,
    1,
    "Enter Send  Ctrl+O Attach  F6 View  Ctrl+J New line  Tab Focus",
    "Enter 发送  Ctrl+O 附件  F6 预览  Ctrl+J 换行  Tab 切换焦点",
    "Enter 傳送  Ctrl+O 附件  F6 預覽  Ctrl+J 換行  Tab 切換焦點",
    "Enter 送信  Ctrl+O 添付  F6 表示  Ctrl+J 改行  Tab 切替",
    "Enter 전송  Ctrl+O 첨부  F6 보기  Ctrl+J 줄 바꿈  Tab 전환"
);
label!(
    compose,
    1,
    "Message…",
    "输入消息…",
    "輸入訊息…",
    "メッセージを入力…",
    "메시지 입력…"
);
label!(
    draft_pending,
    1,
    "Draft pending",
    "草稿待同步",
    "草稿待同步",
    "下書きの同期待ち",
    "초안 동기화 대기 중"
);
label!(
    draft_saved,
    1,
    "Draft synced    Ctrl+U Clear",
    "草稿已同步    Ctrl+U 清空",
    "草稿已同步    Ctrl+U 清空",
    "下書き同期済み   Ctrl+U 消去",
    "초안 동기화 완료    Ctrl+U 지우기"
);
label!(
    history,
    1,
    "↑ History    PgDn Next page",
    "↑ 正在查看历史消息    PgDn 向下翻页",
    "↑ 正在檢視歷史訊息    PgDn 下一頁",
    "↑ 過去のメッセージ   PgDn 次へ",
    "↑ 이전 메시지    PgDn 다음 페이지"
);
label!(
    pages,
    1,
    "PgUp / PgDn Page    Esc Chats",
    "PgUp / PgDn 翻页    Esc 返回列表",
    "PgUp / PgDn 翻頁    Esc 返回清單",
    "PgUp / PgDn ページ   Esc 一覧へ",
    "PgUp / PgDn 페이지   Esc 목록"
);
label!(
    draft_badge,
    1,
    "[Unsynced draft]",
    "[草稿待同步]",
    "[草稿待同步]",
    "[下書き・未同期]",
    "[초안 동기화 대기]"
);
label!(
    draft,
    1,
    "[Draft]",
    "[草稿]",
    "[草稿]",
    "[下書き]",
    "[초안]"
);
label!(
    start_chat,
    1,
    "Enter to chat",
    "按 Enter 聊天",
    "按 Enter 聊天",
    "Enter でチャット",
    "Enter 채팅"
);
label!(
    chat_list,
    1,
    "Ripple   /   Chats",
    "Ripple   /   会话",
    "Ripple   /   對話",
    "Ripple   /   チャット",
    "Ripple   /   채팅"
);
label!(search, 1, "Search", "搜索", "搜尋", "検索", "검색");
label!(
    search_chats,
    1,
    "Ctrl+F  Find chats",
    "Ctrl+F  搜索会话",
    "Ctrl+F  搜尋對話",
    "Ctrl+F  チャット検索",
    "Ctrl+F  채팅 검색"
);
label!(chats, 1, "Chats", "会话", "對話", "チャット", "채팅");
label!(requests, 1, "Requests", "申请", "申請", "申請", "요청");
label!(
    no_results,
    1,
    "No matching chats",
    "未找到匹配的会话",
    "找不到符合的對話",
    "該当するチャットなし",
    "일치하는 채팅 없음"
);
label!(
    empty_chats,
    1,
    "F3 to add a friend",
    "暂无会话 · F3 添加好友",
    "暫無對話 · F3 新增好友",
    "F3 で友だち追加",
    "F3 친구 추가"
);
label!(group_tag, 1, "Group", "群", "群", "グループ", "그룹");
label!(
    chat_keys,
    1,
    "↑↓ Select   Enter Chat",
    "↑↓ 选择   Enter 聊天",
    "↑↓ 選擇   Enter 聊天",
    "↑↓ 選択   Enter 開く",
    "↑↓ 선택   Enter 채팅"
);
label!(
    sidebar_keys,
    1,
    "F4 Me  F7 Settings  F1 ?",
    "F4 我  F7 设置  F1 ?",
    "F4 我  F7 設定  F1 ?",
    "F4 自分  F7 設定  F1 ?",
    "F4 나  F7 설정  F1 ?"
);
label!(
    thinking,
    0,
    "Thinking…",
    "思考中…",
    "思考中…",
    "考え中…",
    "생각 중…"
);
label!(
    revoked,
    0,
    "Session revoked. Please sign in again.",
    "会话已撤销，请重新登录。",
    "工作階段已撤銷，請重新登入。",
    "セッションが無効です。再度ログインしてください。",
    "세션이 만료되었습니다. 다시 로그인하세요."
);
label!(
    bad_command,
    1,
    "Check the command, ID, email or bio",
    "请检查命令、ID、邮箱或个签长度",
    "請檢查指令、ID、電子郵件或簡介",
    "コマンド、ID、メール、自己紹介を確認してください",
    "명령, ID, 이메일 또는 자기소개를 확인하세요"
);
label!(
    pick_request,
    1,
    "Select an incoming request",
    "请选择一条收到的申请",
    "請選擇收到的申請",
    "届いた申請を選択してください",
    "받은 요청을 선택하세요"
);
label!(
    incoming,
    1,
    "Incoming",
    "收到申请",
    "收到申請",
    "申請あり",
    "받은 요청"
);
label!(
    pending,
    1,
    "Pending",
    "等待通过",
    "等待通過",
    "承認待ち",
    "승인 대기"
);
label!(
    friend,
    1,
    "Friend",
    "已是好友",
    "已是好友",
    "友だち",
    "친구"
);
label!(unread, 1, "unread", "未读", "未讀", "未読", "읽지 않음");
label!(
    tools_small,
    1,
    "F2 Groups  F3 People  F4 Me  F7 Setup",
    "F2 群聊  F3 联系人  F4 我  F7 设置",
    "F2 群組  F3 聯絡人  F4 我  F7 設定",
    "F2 グループ F3 連絡先 F4 自分 F7 設定",
    "F2 그룹  F3 연락처  F4 나  F7 설정"
);
label!(
    tools,
    1,
    "F2 Groups   F3 Contacts   F4 Profile   F5 Reload   F7 Settings   F1 Help",
    "F2 群聊   F3 联系人   F4 我的资料   F5 刷新   F7 设置   F1 帮助",
    "F2 群組   F3 聯絡人   F4 我的資料   F5 重新整理   F7 設定   F1 說明",
    "F2 グループ   F3 連絡先   F4 プロフィール   F5 更新   F7 設定   F1 ヘルプ",
    "F2 그룹   F3 연락처   F4 프로필   F5 새로 고침   F7 설정   F1 도움말"
);
label!(
    shortcuts,
    1,
    "Keyboard shortcuts",
    "快捷键   /   邮箱账号",
    "快速鍵",
    "ショートカット",
    "단축키"
);
label!(
    focus_keys,
    1,
    "Tab Focus    Ctrl+F Find chats",
    "Tab 切换焦点    Ctrl+F 搜索会话",
    "Tab 切換焦點    Ctrl+F 搜尋對話",
    "Tab 切替    Ctrl+F チャット検索",
    "Tab 전환    Ctrl+F 채팅 검색"
);
label!(
    nav_keys,
    1,
    "↑↓ Select   Enter Open   Esc Back",
    "↑↓ 选择    Enter 打开    Esc 返回",
    "↑↓ 選擇    Enter 開啟    Esc 返回",
    "↑↓ 選択    Enter 開く    Esc 戻る",
    "↑↓ 선택    Enter 열기    Esc 뒤로"
);
label!(
    scroll_keys,
    1,
    "PgUp / PgDn Page or mouse wheel",
    "PgUp / PgDn 翻页    鼠标点击或滚动",
    "PgUp / PgDn 翻頁    滑鼠點擊或捲動",
    "PgUp / PgDn ページ   マウスで操作",
    "PgUp / PgDn 페이지   마우스 스크롤"
);
label!(
    line_keys,
    1,
    "Ctrl+J New line   I Group info",
    "Ctrl+J 换行    群聊按 I 查看详情",
    "Ctrl+J 換行    I 群組詳情",
    "Ctrl+J 改行    I グループ情報",
    "Ctrl+J 줄 바꿈    I 그룹 정보"
);
label!(
    clear_keys,
    1,
    "Drafts auto-sync    Ctrl+U Clear",
    "输入时自动同步文字草稿    Ctrl+U 清空",
    "自動同步草稿    Ctrl+U 清空",
    "下書き自動同期    Ctrl+U 消去",
    "초안 자동 동기화    Ctrl+U 지우기"
);
#[cfg(windows)]
label!(
    windows_attach,
    1,
    "Private chat   Ctrl+O Attach  F6 View",
    "私聊 Ctrl+O 发送附件    F6 选择附件",
    "私訊 Ctrl+O 傳送附件   F6 選取附件",
    "個人 Ctrl+O 添付   F6 選択",
    "개인 채팅 Ctrl+O 첨부   F6 선택"
);
#[cfg(target_os = "linux")]
label!(
    linux_attach,
    1,
    "Private chat   Ctrl+O Path  F6 Files",
    "私聊 Ctrl+O 输入路径    F6 预览或另存",
    "私訊 Ctrl+O 輸入路徑   F6 預覽或另存",
    "個人 Ctrl+O パス   F6 表示・保存",
    "개인 채팅 Ctrl+O 경로   F6 보기·저장"
);
label!(
    add_keys,
    1,
    "A ID or email   Y Accept   N Decline",
    "A 输入 ID 或邮箱    Y 同意    N 拒绝",
    "A 輸入 ID 或信箱    Y 同意    N 拒絕",
    "A ID・メール    Y 承認    N 拒否",
    "A ID 또는 이메일   Y 수락   N 거절"
);
label!(
    quit_keys,
    1,
    "F5 Reload   Q Close   L Sign out",
    "F5 刷新    Q 保留登录并关闭    L 退出登录",
    "F5 重新整理  Q 關閉  L 登出",
    "F5 更新    Q 閉じる    L ログアウト",
    "F5 새로 고침   Q 닫기   L 로그아웃"
);
label!(
    find_keys,
    1,
    "/find ID or email   /add ID or email",
    "/find ID或邮箱    /add ID或邮箱",
    "/find ID或信箱   /add ID或信箱",
    "/find ID・メール   /add ID・メール",
    "/find ID 또는 이메일   /add ID 또는 이메일"
);
label!(
    settings_keys,
    1,
    "F4 Edit profile   F7 Language",
    "F4 编辑个人资料    F7 语言设置",
    "F4 編輯個人資料   F7 語言設定",
    "F4 プロフィール編集   F7 言語設定",
    "F4 프로필 편집   F7 언어 설정"
);
label!(
    back,
    1,
    "Press any key to return",
    "按任意键返回",
    "按任意鍵返回",
    "いずれかのキーで戻る",
    "아무 키나 누르면 돌아갑니다"
);
label!(
    clear_gender,
    1,
    "Clear public gender?",
    "清除公开性别？",
    "清除公開性別？",
    "公開中の性別を消去しますか？",
    "공개 성별을 지울까요?"
);
label!(
    clear_bio,
    1,
    "Clear public bio?",
    "清除公开个签？",
    "清除公開簡介？",
    "公開中の自己紹介を消去しますか？",
    "공개 자기소개를 지울까요?"
);
label!(
    logout,
    1,
    "Sign out and remove the saved session?",
    "退出登录并移除本机保存的会话？",
    "登出並移除本機儲存的工作階段？",
    "ログアウトしてセッションを削除しますか？",
    "로그아웃하고 저장된 세션을 삭제할까요?"
);
label!(
    quit,
    1,
    "Close Ripple and stay signed in?",
    "关闭 Ripple 并保留登录状态？",
    "關閉 Ripple 並保持登入？",
    "ログインしたまま Ripple を閉じますか？",
    "로그인을 유지하고 Ripple을 닫을까요?"
);
label!(
    confirm,
    1,
    "Confirm action",
    "确认操作",
    "確認操作",
    "操作の確認",
    "작업 확인"
);
label!(
    yes_no,
    1,
    "Enter Confirm    Esc Cancel",
    "Enter 确认    Esc 取消",
    "Enter 確認    Esc 取消",
    "Enter 確定    Esc キャンセル",
    "Enter 확인    Esc 취소"
);
label!(
    command,
    1,
    "Command   /   ID or full email address",
    "输入命令   /   支持用户 ID 或完整邮箱地址",
    "輸入指令   /   ID 或完整電子郵件地址",
    "コマンド   /   ID またはメールアドレス",
    "명령   /   ID 또는 이메일 주소"
);
label!(
    continue_keys,
    1,
    "Enter Continue    Esc Cancel",
    "Enter 继续    Esc 取消",
    "Enter 繼續    Esc 取消",
    "Enter 次へ    Esc キャンセル",
    "Enter 계속    Esc 취소"
);
label!(owner, 1, "Owner", "群主", "群主", "オーナー", "그룹장");
label!(
    talk_keys,
    1,
    "Enter Chat    ↑↓ Select    Esc Back",
    "Enter 聊天    ↑↓ 切换    Esc 返回",
    "Enter 聊天    ↑↓ 切換    Esc 返回",
    "Enter チャット  ↑↓ 選択  Esc 戻る",
    "Enter 채팅   ↑↓ 선택   Esc 뒤로"
);
label!(
    decide_keys,
    1,
    "Y Accept    N Decline    Esc Back",
    "Y 同意    N 拒绝    Esc 返回",
    "Y 同意    N 拒絕    Esc 返回",
    "Y 承認    N 拒否    Esc 戻る",
    "Y 수락    N 거절    Esc 뒤로"
);
label!(
    select_keys,
    1,
    "↑↓ Select    Esc Back",
    "↑↓ 切换    Esc 返回",
    "↑↓ 切換    Esc 返回",
    "↑↓ 選択    Esc 戻る",
    "↑↓ 선택    Esc 뒤로"
);
label!(
    contacts,
    1,
    "Contacts and requests",
    "联系人与好友申请",
    "聯絡人與好友申請",
    "連絡先と友だち申請",
    "연락처 및 친구 요청"
);
label!(
    groups,
    1,
    "My groups",
    "我的群聊",
    "我的群組",
    "自分のグループ",
    "내 그룹"
);
label!(
    no_contacts,
    1,
    "No contacts. Press A to add a friend.",
    "暂无联系人，按 A 添加好友。",
    "暫無聯絡人，按 A 新增好友。",
    "連絡先がありません。A で友だち追加。",
    "연락처가 없습니다. A로 친구를 추가하세요."
);
label!(
    no_groups,
    1,
    "No groups. F3 to see contacts.",
    "暂无群聊。按 F3 查看联系人。",
    "暫無群組。按 F3 檢視聯絡人。",
    "グループはありません。F3 で連絡先へ。",
    "그룹이 없습니다. F3으로 연락처를 확인하세요."
);
label!(
    contact_keys,
    1,
    "Enter Chat  A Add  Y Accept  N Decline",
    "Enter 和好友聊天    A 添加    Y 同意    N 拒绝",
    "Enter 聊天   A 新增   Y 同意   N 拒絕",
    "Enter 会話  A 追加  Y 承認  N 拒否",
    "Enter 채팅  A 추가  Y 수락  N 거절"
);
label!(
    group_keys,
    1,
    "↑↓ Select  Enter Chat  I Info  Esc Back",
    "↑↓ 选择   Enter 聊天   I 详情   Esc 会话",
    "↑↓ 選擇  Enter 聊天  I 詳情  Esc 對話",
    "↑↓ 選択  Enter 会話  I 情報  Esc 戻る",
    "↑↓ 선택  Enter 채팅  I 정보  Esc 뒤로"
);

macro_rules! message {
    ($id:ident($arg:ident : $ty:ty), $en:literal, $cn:literal, $tw:literal, $ja:literal, $ko:literal $(,)?) => {
        pub(crate) fn $id($arg: $ty) -> String {
            match crate::language::column(1) {
                0 => format!($en, $arg = $arg),
                2 => format!($tw, $arg = $arg),
                3 => format!($ja, $arg = $arg),
                4 => format!($ko, $arg = $arg),
                _ => format!($cn, $arg = $arg),
            }
        }
    };
}
message!(add(who: &str), "Send a friend request to {who}?", "向 {who} 发送好友申请？", "要傳送好友申請給 {who} 嗎？", "{who} に友だち申請を送りますか？", "{who} 님에게 친구 요청을 보낼까요?");
message!(requested(id: i32), "Request sent to #{id}", "已向 #{id} 发送申请", "已傳送申請給 #{id}", "#{id} に申請しました", "#{id} 님에게 요청을 보냈습니다");
message!(accepted(id: i32), "Accepted the request from #{id}", "已同意 #{id} 的申请", "已接受 #{id} 的申請", "#{id} の申請を承認しました", "#{id} 님의 요청을 수락했습니다");
message!(declined(id: i32), "Declined the request from #{id}", "已拒绝 #{id} 的申请", "已拒絕 #{id} 的申請", "#{id} の申請を拒否しました", "#{id} 님의 요청을 거절했습니다");
message!(allow(id: i32), "Accept the request from #{id}?", "同意 #{id} 的申请？", "接受 #{id} 的申請？", "#{id} の申請を承認しますか？", "#{id} 님의 요청을 수락할까요?");
message!(deny(id: i32), "Decline the request from #{id}?", "拒绝 #{id} 的申请？", "拒絕 #{id} 的申請？", "#{id} の申請を拒否しますか？", "#{id} 님의 요청을 거절할까요?");
#[cfg(target_os = "linux")]
message!(destination(id: i64), "Save #{id} to a new file", "另存 #{id} 到新文件，不覆盖已有文件", "將 #{id} 另存為新檔案", "#{id} を新しいファイルに保存", "#{id}을 새 파일로 저장");
label!(
    trust,
    1,
    "Only open files from people you trust",
    "仅打开来自可信联系人的附件",
    "只開啟來自可信任聯絡人的附件",
    "信頼できる相手の添付ファイルのみ開いてください",
    "신뢰하는 사람의 파일만 여세요"
);
#[cfg(target_os = "linux")]
label!(
    linux_open,
    1,
    "Y Open in default app   N/Esc Cancel",
    "Y 用默认应用打开    N 或 Esc 取消",
    "Y 用預設應用程式開啟   N/Esc 取消",
    "Y 既定のアプリで開く   N/Esc 中止",
    "Y 기본 앱으로 열기   N/Esc 취소"
);
#[cfg(target_os = "linux")]
label!(
    linux_path,
    1,
    "Photo, audio or MP4 path ≤16 MiB",
    "输入本地图片、音频或 MP4 路径 ≤16 MiB",
    "輸入圖片、音訊或 MP4 路徑 ≤16 MiB",
    "画像・音声・MP4 のパス ≤16 MiB",
    "사진, 오디오, MP4 경로 ≤16 MiB"
);
#[cfg(target_os = "linux")]
label!(
    linux_send_file,
    1,
    "Enter Send   Ctrl+U Clear   Esc Cancel",
    "Enter 发送附件    Ctrl+U 清空    Esc 取消",
    "Enter 傳送   Ctrl+U 清空   Esc 取消",
    "Enter 送信   Ctrl+U 消去   Esc 中止",
    "Enter 전송   Ctrl+U 지우기   Esc 취소"
);
#[cfg(target_os = "linux")]
label!(
    linux_save_file,
    1,
    "Enter Save   Ctrl+U Clear   Esc Cancel",
    "Enter 保存    Ctrl+U 清空    Esc 取消",
    "Enter 儲存   Ctrl+U 清空   Esc 取消",
    "Enter 保存   Ctrl+U 消去   Esc 中止",
    "Enter 저장   Ctrl+U 지우기   Esc 취소"
);
#[cfg(target_os = "linux")]
label!(
    linux_paste,
    1,
    "Paste one path up to 4096 bytes",
    "请粘贴单个路径，最长 4096 字节",
    "請貼上一個路徑，最多 4096 位元組",
    "パスは 1 つ、4096 バイトまでです",
    "경로 하나만 붙여 넣으세요. 최대 4096바이트"
);
#[cfg(target_os = "linux")]
label!(
    linux_expired,
    1,
    "Attachment unavailable. Esc to return",
    "附件已失效，请按 Esc 返回",
    "附件已失效，請按 Esc 返回",
    "無効な添付ファイルです。Esc で戻る",
    "첨부 파일 만료. Esc로 돌아가기"
);
#[cfg(target_os = "linux")]
label!(
    linux_need_path,
    1,
    "Enter a file path",
    "请输入文件路径",
    "請輸入檔案路徑",
    "ファイルのパスを入力してください",
    "파일 경로를 입력하세요"
);
#[cfg(target_os = "linux")]
label!(
    linux_no_viewer,
    1,
    "No xdg-open. Press S to save",
    "未找到 xdg-open，请按 S 另存",
    "找不到 xdg-open，按 S 另存",
    "xdg-open がありません。S で保存",
    "xdg-open 없음. S로 저장"
);
#[cfg(target_os = "linux")]
label!(
    linux_no_gui,
    1,
    "No desktop. Press S to save",
    "没有图形桌面，请按 S 另存",
    "無桌面環境，按 S 另存",
    "デスクトップがありません。S で保存",
    "데스크톱 없음. S로 저장"
);
#[cfg(target_os = "linux")]
label!(
    linux_format,
    1,
    "No preview. Press S to save",
    "不支持预览此格式，请按 S 另存",
    "無法預覽此格式，按 S 另存",
    "プレビュー非対応です。S で保存",
    "미리 보기 불가. S로 저장"
);
#[cfg(target_os = "linux")]
label!(
    linux_error,
    1,
    "Check the default app or press S to save",
    "无法打开附件，请检查默认应用或按 S 另存",
    "請檢查預設應用程式或按 S 另存",
    "既定のアプリを確認するか S で保存",
    "기본 앱을 확인하거나 S로 저장하세요"
);
#[cfg(target_os = "linux")]
label!(
    linux_launched,
    1,
    "Opening file. Press S to save instead",
    "已请求打开附件，未显示时可按 S 另存",
    "已要求開啟附件，未顯示時按 S 另存",
    "開いています。表示されない場合は S で保存",
    "파일을 여는 중입니다. S로 저장할 수 있습니다"
);
#[cfg(windows)]
label!(
    windows_title,
    1,
    "Ripple · Open attachment",
    "Ripple · 打开附件",
    "Ripple · 開啟附件",
    "Ripple · 添付ファイルを開く",
    "Ripple · 첨부 파일 열기"
);
#[cfg(windows)]
label!(
    windows_open,
    1,
    "Open with the default app?",
    "使用系统默认应用打开？",
    "使用系統預設應用程式開啟？",
    "既定のアプリで開きますか？",
    "기본 앱으로 열까요?"
);
#[cfg(windows)]
label!(
    windows_viewer,
    1,
    "Check your default viewer or player",
    "请检查系统默认查看器或播放器设置",
    "請檢查預設檢視器或播放器設定",
    "既定のビューアやプレーヤーを確認してください",
    "기본 뷰어 또는 플레이어를 확인하세요"
);
label!(
    bad_format,
    1,
    "Invalid attachment format",
    "附件格式校验失败",
    "附件格式驗證失敗",
    "添付ファイルの形式が無効です",
    "잘못된 첨부 파일 형식"
);
label!(
    cannot_open,
    1,
    "Cannot open attachment",
    "无法打开附件",
    "無法開啟附件",
    "添付ファイルを開けません",
    "첨부 파일을 열 수 없습니다"
);
label!(
    ended_error,
    1,
    "Cannot connect or session ended",
    "无法连接或会话已结束",
    "無法連線或工作階段已結束",
    "接続できないか、セッションが終了しました",
    "연결할 수 없거나 세션이 종료되었습니다"
);
label!(
    enter_close,
    1,
    "Press Enter to close",
    "按 Enter 关闭",
    "按 Enter 關閉",
    "Enter で閉じる",
    "Enter로 닫기"
);
label!(
    missing_key,
    1,
    "This device doesn’t have the key for this message",
    "此设备没有这条消息的密钥",
    "此裝置沒有這則訊息的金鑰",
    "この端末には、このメッセージの鍵がありません",
    "이 기기에 이 메시지의 키가 없습니다"
);
label!(
    invalid_message,
    1,
    "Message verification failed",
    "消息未通过加密验证",
    "訊息未通過加密驗證",
    "メッセージの検証に失敗しました",
    "메시지 암호화 검증에 실패했습니다"
);
label!(
    signup_sent,
    0,
    "Check your inbox for the registration code.",
    "请查收注册验证码。",
    "請查收註冊驗證碼。",
    "登録用コードをメールで確認してください。",
    "등록 인증 코드를 이메일에서 확인하세요."
);
label!(
    reset_sent,
    0,
    "If this email is registered, check your inbox for a reset code.",
    "若该邮箱已注册，请查收重置验证码。",
    "若已註冊，請查收重設驗證碼。",
    "登録済みの場合は再設定コードが届きます。",
    "가입된 이메일이라면 재설정 코드가 전송됩니다."
);
label!(
    lost_enter,
    0,
    "Connection lost. Press Enter to exit.",
    "连接已断开，按 Enter 退出。",
    "連線中斷，按 Enter 離開。",
    "切断されました。Enter で終了します。",
    "연결이 끊어졌습니다. Enter로 종료하세요."
);
label!(
    password_new,
    0,
    "New password (15-128 characters): ",
    "新密码（15–128 个字符）：",
    "新密碼（15–128 個字元）：",
    "新しいパスワード（15～128 文字）：",
    "새 비밀번호(15~128자): "
);
label!(
    password_rules,
    0,
    "Use 15-128 characters, including a non-space character and no control characters.",
    "请输入 15–128 个字符，不能全为空格或包含控制字符。",
    "請輸入 15–128 個字元，不能全是空格或含控制字元。",
    "空白のみや制御文字を避け、15～128 文字で入力してください。",
    "공백만 사용하거나 제어 문자를 포함하지 말고 15~128자로 입력하세요."
);
label!(
    confirm_password,
    0,
    "Confirm password: ",
    "确认密码：",
    "確認密碼：",
    "パスワードの確認：",
    "비밀번호 확인: "
);
label!(
    different_password,
    0,
    "Passwords do not match. No email sent.",
    "两次输入的密码不一致，邮件未发送。",
    "密碼不符，未傳送郵件。",
    "パスワードが一致しないため、メールは送信されませんでした。",
    "비밀번호가 일치하지 않아 이메일을 보내지 않았습니다."
);
label!(
    wait,
    0,
    "Too many requests. Please wait before trying again.",
    "请求过多，请稍后再试。",
    "請求過多，請稍後再試。",
    "しばらくしてからやり直してください。",
    "요청이 너무 많습니다. 잠시 후 다시 시도하세요."
);
label!(
    code,
    0,
    "Verification code: ",
    "验证码：",
    "驗證碼：",
    "確認コード：",
    "인증 코드: "
);
label!(
    code_digits,
    0,
    "Enter exactly six digits.",
    "请输入六位数字。",
    "請輸入六位數字。",
    "数字 6 桁を入力してください。",
    "숫자 6자리를 입력하세요."
);
label!(
    bad_registration,
    0,
    "Invalid or expired registration code.",
    "注册验证码无效或已过期。",
    "註冊驗證碼無效或已過期。",
    "登録コードが無効か期限切れです。",
    "등록 코드가 유효하지 않거나 만료되었습니다."
);
label!(
    bad_reset,
    0,
    "Invalid or expired reset code.",
    "重置验证码无效或已过期。",
    "重設驗證碼無效或已過期。",
    "再設定コードが無効か期限切れです。",
    "재설정 코드가 유효하지 않거나 만료되었습니다."
);
label!(
    exists,
    0,
    "This account already exists. Sign in with its password.",
    "账号已存在，请使用密码登录。",
    "帳號已存在，請使用密碼登入。",
    "登録済みのパスワードでログインしてください。",
    "이미 가입한 계정입니다. 비밀번호로 로그인하세요."
);
label!(
    exhausted,
    0,
    "Verification attempts exhausted. Request a new code.",
    "验证次数已用完，请重新获取验证码。",
    "驗證次數已用完，請重新取得驗證碼。",
    "試行回数の上限です。新しいコードを取得してください。",
    "인증 횟수를 초과했습니다. 새 코드를 요청하세요."
);
label!(
    email_account,
    0,
    "Email account",
    "邮箱账号",
    "電子郵件帳號",
    "メールアカウント",
    "이메일 계정"
);
label!(
    login_choices,
    0,
    "[Enter] Sign in    [R] Register    [F] Reset password    [Q] Quit",
    "[Enter] 登录    [R] 注册    [F] 重置密码    [Q] 退出",
    "[Enter] 登入    [R] 註冊    [F] 重設密碼    [Q] 離開",
    "[Enter] ログイン    [R] 登録    [F] パスワード再設定    [Q] 終了",
    "[Enter] 로그인    [R] 가입    [F] 비밀번호 재설정    [Q] 종료"
);
label!(
    email_prompt,
    0,
    "Email: ",
    "邮箱：",
    "電子郵件：",
    "メールアドレス：",
    "이메일: "
);
label!(
    email_error,
    0,
    "Enter a valid email address.",
    "请输入有效邮箱地址。",
    "請輸入有效的電子郵件地址。",
    "正しいメールアドレスを入力してください。",
    "올바른 이메일 주소를 입력하세요."
);
label!(
    register,
    0,
    "Create account",
    "创建账号",
    "建立帳號",
    "アカウント登録",
    "계정 만들기"
);
label!(
    reset,
    0,
    "Reset password",
    "重置密码",
    "重設密碼",
    "パスワード再設定",
    "비밀번호 재설정"
);
label!(
    verify_email,
    0,
    "Verify your email",
    "验证邮箱",
    "驗證電子郵件",
    "メールの確認",
    "이메일 인증"
);
label!(
    blank_back,
    0,
    "  Leave the new password or verification code blank to go back.",
    "  新密码或验证码留空可返回。",
    "  新密碼或驗證碼留空即可返回。",
    "  新しいパスワードまたは確認コードを空欄にすると戻ります。",
    "  새 비밀번호나 코드를 비워 두면 돌아갑니다."
);
label!(
    reset_logout,
    0,
    "  Resetting your password signs you out on all devices.",
    "  重置密码会退出所有设备的登录。",
    "  重設密碼會登出所有裝置。",
    "  パスワードを再設定すると全端末からログアウトします。",
    "  비밀번호를 재설정하면 모든 기기에서 로그아웃됩니다."
);
label!(
    registered,
    0,
    "Registered   /   Sign in",
    "注册成功   /   登录",
    "註冊成功   /   登入",
    "登録完了   /   ログイン",
    "가입 완료   /   로그인"
);
label!(
    password,
    0,
    "Password",
    "密码",
    "密碼",
    "パスワード",
    "비밀번호"
);
label!(
    login_back,
    0,
    "[Enter] Sign in    [B] Back > ",
    "[Enter] 登录    [B] 返回 > ",
    "[Enter] 登入    [B] 返回 > ",
    "[Enter] ログイン    [B] 戻る > ",
    "[Enter] 로그인    [B] 뒤로 > "
);
label!(
    reset_ok,
    0,
    "Password reset. Sign in with your new password.",
    "密码已重置，请用新密码登录。",
    "密碼已重設，請用新密碼登入。",
    "新しいパスワードでログインしてください。",
    "새 비밀번호로 로그인하세요."
);
label!(
    back_blank,
    0,
    "Leave the password blank to go back.",
    "密码留空可返回。",
    "密碼留空即可返回。",
    "パスワードを空欄にすると戻ります。",
    "비밀번호를 비우면 돌아갑니다."
);
label!(
    password_prompt,
    0,
    "Password: ",
    "密码：",
    "密碼：",
    "パスワード：",
    "비밀번호: "
);
label!(
    signed_in,
    0,
    "Signed in.",
    "已登录。",
    "已登入。",
    "ログインしました。",
    "로그인했습니다."
);
label!(
    wrong_password,
    0,
    "Incorrect email or password.",
    "邮箱或密码错误。",
    "電子郵件或密碼錯誤。",
    "メールアドレスまたはパスワードが違います。",
    "이메일 또는 비밀번호가 올바르지 않습니다."
);
label!(
    expired,
    0,
    "This session has expired. Please sign in again.",
    "会话已过期，请重新登录。",
    "工作階段已過期，請重新登入。",
    "セッションが切れました。再度ログインしてください。",
    "세션이 만료되었습니다. 다시 로그인하세요."
);
label!(
    retry_profile,
    0,
    "Profile edit saved for retry on next sign-in.",
    "资料修改已保留，下次登录将重试。",
    "資料變更已保留，下次登入時會重試。",
    "次のログイン時にプロフィールの更新を再試行します。",
    "다음 로그인 시 프로필 변경을 다시 시도합니다."
);
label!(
    rejected_profile,
    0,
    "Profile edit rejected",
    "无法更新资料",
    "無法更新資料",
    "プロフィールを更新できません",
    "프로필을 업데이트할 수 없습니다"
);
label!(
    closed,
    0,
    "Closed. Session saved.",
    "已关闭，下次将自动登录。",
    "已關閉，下次將自動登入。",
    "終了しました。ログイン状態は保持されます。",
    "종료했습니다. 로그인 상태가 유지됩니다."
);
label!(
    signed_out,
    0,
    "Signed out.",
    "已退出登录。",
    "已登出。",
    "ログアウトしました。",
    "로그아웃했습니다."
);
label!(
    restored,
    0,
    "Session restored.",
    "已恢复登录。",
    "已恢復登入。",
    "セッションを復元しました。",
    "로그인을 복원했습니다."
);
