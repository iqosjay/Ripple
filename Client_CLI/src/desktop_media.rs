//! Share the terminal's file checks and encoding with the Linux desktop.
use super::*;
use ripple_client_core::{Client, Status};

pub fn upload(client: &mut Client, room: i32, op: &[u8], path: &Path) -> Result<(), Status> {
    let item = prepare(path).map_err(|_| Status::Invalid)?;
    let (width, height, duration) = match item.kind {
        Kind::Image(width, height) => (width as i32, height as i32, 0),
        Kind::Voice(duration) => (0, 0, duration as i64),
        Kind::Round => (0, 0, 0),
    };
    client.send_media(room, op, &item.data, item.mime, width, height, duration)
}

pub fn avatar(path: &Path) -> Result<Vec<u8>, Status> {
    let item = prepare(path).map_err(|_| Status::Invalid)?;
    if !matches!(item.kind, Kind::Image(..)) {
        return Err(Status::Invalid);
    }
    let photo = decode(&item.data, 4096).ok_or(Status::Invalid)?;
    let mut jpg = Vec::new();
    // Crop before resizing so an extremely wide or tall photo cannot inflate the intermediate image.
    let side = photo.width().min(photo.height());
    let square = photo
        .crop_imm(
            (photo.width() - side) / 2,
            (photo.height() - side) / 2,
            side,
            side,
        )
        .resize_exact(512, 512, FilterType::Lanczos3);
    JpegEncoder::new_with_quality(&mut jpg, 90)
        .encode_image(&square.to_rgb8())
        .map_err(|_| Status::Invalid)?;
    Ok(jpg)
}

pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_new(path, bytes)
}
