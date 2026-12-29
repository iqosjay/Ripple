//! Both queries run under the same authorization and transaction snapshot.
use ripple_wire::rl::{get_history_request::Seek, ErrorCode};

type Result<T> = std::result::Result<T, ErrorCode>;

pub(crate) fn display(
    body: ripple_wire::rl::MessageBody,
    include_media: bool,
) -> Result<ripple_wire::rl::MessageBody> {
    use ripple_wire::rl::{self, message_body::Content};
    if include_media {
        return Ok(body);
    }
    let preview = match body.content.as_ref() {
        Some(Content::Text(_) | Content::Sealed(_) | Content::Call(_)) => return Ok(body),
        Some(Content::Image(_)) => "🖼️",
        Some(Content::Audio(_)) => "🎧",
        Some(Content::File(_)) => "🎬",
        _ => return Err(ErrorCode::Internal),
    };
    Ok(rl::MessageBody {
        content: Some(Content::Text(rl::TextContent {
            text: preview.to_owned(),
            mentions: vec![],
        })),
    })
}

pub(crate) fn window<T>(
    seek: Option<Seek>,
    before: Option<i64>,
    limit: usize,
    mut fetch: impl FnMut(i64, bool, usize) -> Result<Vec<T>>,
) -> Result<(Vec<T>, bool, bool)> {
    if before.is_some() && seek.is_some() {
        return Err(ErrorCode::InvalidArgument);
    }
    match seek {
        Some(Seek::AfterMessageId(id)) if id > 0 => {
            let mut rows = fetch(id, true, limit + 1)?;
            let more = rows.len() > limit;
            rows.truncate(limit);
            Ok((rows, false, more))
        }
        Some(Seek::AroundMessageId(id)) if id > 0 => {
            let mut earlier = fetch(id, false, limit + 1)?;
            let mut later = fetch(id - 1, true, limit + 1)?;
            let take = later.len().min(limit - earlier.len().min(limit / 2));
            let older = earlier.len() > limit - take;
            let newer = later.len() > take;
            earlier.truncate(limit - take);
            earlier.reverse();
            later.truncate(take);
            earlier.extend(later);
            Ok((earlier, older, newer))
        }
        None => {
            let mut rows = fetch(before.unwrap_or(i64::MAX), false, limit + 1)?;
            let older = rows.len() > limit;
            rows.truncate(limit);
            rows.reverse();
            Ok((rows, older, false))
        }
        _ => Err(ErrorCode::InvalidArgument),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(seek: Option<Seek>, before: Option<i64>) -> Result<(Vec<i64>, bool, bool)> {
        window(seek, before, 4, |id, newer, n| {
            let mut rows: Vec<_> = (1..=12)
                .filter(|v| *v != 6 && if newer { *v > id } else { *v < id })
                .collect();
            if !newer {
                rows.reverse();
            }
            rows.truncate(n);
            Ok(rows)
        })
    }
    #[test]
    fn restores_around_visible_and_removed_messages() {
        assert_eq!(
            read(Some(Seek::AroundMessageId(6)), None).unwrap(),
            (vec![4, 5, 7, 8], true, true)
        );
        assert_eq!(
            read(Some(Seek::AroundMessageId(1)), None).unwrap(),
            (vec![1, 2, 3, 4], false, true)
        );
        assert_eq!(
            read(Some(Seek::AroundMessageId(12)), None).unwrap(),
            (vec![9, 10, 11, 12], true, false)
        );
        assert_eq!(
            read(Some(Seek::AfterMessageId(8)), None).unwrap(),
            (vec![9, 10, 11, 12], false, false)
        );
        assert_eq!(
            read(None, Some(5)).unwrap(),
            (vec![1, 2, 3, 4], false, false)
        );
        assert!(read(Some(Seek::AfterMessageId(3)), Some(8)).is_err());
        assert!(read(Some(Seek::AroundMessageId(0)), None).is_err());
    }
}
