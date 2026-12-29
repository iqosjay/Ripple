use ripple_client_core::rl::{CallKind, CallRecord, CallState};

/// Shared by terminal chat rows and the Linux desktop conversation preview.
pub fn call_summary(record: &CallRecord) -> String {
    let title = match record.kind() {
        CallKind::Voice => crate::strings::voice_call(),
        CallKind::Video => crate::strings::video_call(),
        _ => crate::strings::call(),
    };
    let status = match record.result() {
        CallState::Ended => {
            let seconds = record.duration_ms / 1000;
            let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
            if hours > 0 {
                return format!("{title}  {hours:02}:{minutes:02}:{seconds:02}");
            }
            return format!("{title}  {minutes:02}:{seconds:02}");
        }
        CallState::Rejected => crate::strings::rejected(),
        CallState::Cancelled => crate::strings::cancelled(),
        CallState::Missed => crate::strings::missed(),
        _ => crate::strings::ended(),
    };
    format!("{title}  {status}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_answered_calls_show_connected_duration() {
        let mut record = CallRecord {
            kind: CallKind::Voice as i32,
            result: CallState::Ended as i32,
            duration_ms: 61_999,
            ..Default::default()
        };
        assert_eq!(call_summary(&record), "语音通话  01:01");
        record.kind = CallKind::Video as i32;
        record.duration_ms = 3_601_000;
        assert_eq!(call_summary(&record), "视频通话  01:00:01");
        record.duration_ms = 0;
        assert_eq!(call_summary(&record), "视频通话  00:00");
        for (state, label) in [
            (CallState::Rejected, "已拒绝"),
            (CallState::Cancelled, "已取消"),
            (CallState::Missed, "未接听"),
        ] {
            record.result = state as i32;
            assert_eq!(call_summary(&record), format!("视频通话  {label}"));
        }
    }
}
