//! A picture of the game, taken once for each press of the hotkey.

use crate::{program, Picture};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder, Window};
use x11rb::rust_connection::RustConnection;

/// gamescope writes the file on its own.
const FILE_TIMEOUT: Duration = Duration::from_secs(3);

/// The picture that gamescope got from the game, in the resolution of the game. Reading the X window does not work
/// there: Vulkan programs give their pictures to gamescope directly.
pub fn from_gamescope() -> Option<Picture> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let socket = newest_socket(&folder)?;
    let file = folder.join(format!("devisio-{}.png", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let mut command = Command::new("gamescopectl");
    command.env("GAMESCOPE_WAYLAND_DISPLAY", &socket).args(["screenshot".as_ref(), file.as_os_str(), "base_plane_only".as_ref()]);
    let picture = match program::run(&mut command, Vec::new(), FILE_TIMEOUT) {
        Ok(out) if out.status.success() => read_when_done(&file),
        Ok(out) => {
            log::warn!("gamescopectl for {socket} ended with {}", out.status);
            None
        }
        Err(e) => {
            log::warn!("no picture of the game from gamescopectl: {e}");
            None
        }
    };
    let _ = std::fs::remove_file(&file);
    picture
}

/// The socket of the gamescope that started last, such as `gamescope-0`.
fn newest_socket(folder: &Path) -> Option<String> {
    let sockets = std::fs::read_dir(folder).ok()?.flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        name.strip_prefix("gamescope-")?.parse::<u32>().ok()?;
        Some((entry.metadata().ok()?.modified().ok()?, name))
    });
    sockets.max().map(|(_, name)| name)
}

fn read_when_done(file: &Path) -> Option<Picture> {
    let deadline = Instant::now() + FILE_TIMEOUT;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
        // The last bytes of a complete PNG
        let is_whole = |data: &Vec<u8>| data.ends_with(b"IEND\xae\x42\x60\x82");
        if let Some(data) = std::fs::read(file).ok().filter(is_whole) {
            return read_png(&data);
        }
    }
    log::warn!("gamescope made no picture of the game");
    None
}

fn read_png(data: &[u8]) -> Option<Picture> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let size = info.color_type.samples();
    if size < 3 {
        return None;
    }
    let rgb = pixels[..info.buffer_size()].chunks_exact(size).flat_map(|p| [p[0], p[1], p[2]]).collect();
    Some(Picture { width: info.width as usize, height: info.height as usize, rgb })
}

/// The content of the window on an X server without gamescope.
pub fn from_window(conn: &RustConnection, window: Window) -> Option<Picture> {
    use x11rb::connection::Connection;
    let size = conn.get_geometry(window).ok()?.reply().ok()?;
    let image = conn.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, size.width, size.height, !0).ok()?.reply().ok()?;
    let format = conn.setup().pixmap_formats.iter().find(|f| f.depth == image.depth)?;
    if format.bits_per_pixel != 32 || image.depth > 32 || image.depth < 24 {
        log::warn!("cannot read a picture with {} bits", image.depth);
        return None;
    }
    let is_little = conn.setup().image_byte_order == ImageOrder::LSB_FIRST;
    let color = |p: &[u8]| if is_little { [p[2], p[1], p[0]] } else { [p[1], p[2], p[3]] };
    let rgb = image.data.chunks_exact(4).flat_map(color).collect();
    Some(Picture { width: size.width.into(), height: size.height.into(), rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pictures_with_and_without_transparency() {
        for (color, bytes) in [(png::ColorType::Rgb, vec![1, 2, 3, 4, 5, 6]), (png::ColorType::Rgba, vec![1, 2, 3, 255, 4, 5, 6, 0])] {
            let mut data = Vec::new();
            let mut encoder = png::Encoder::new(&mut data, 2, 1);
            encoder.set_color(color);
            encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
            assert!(data.ends_with(b"IEND\xae\x42\x60\x82"));
            assert_eq!(read_png(&data), Some(Picture { width: 2, height: 1, rgb: vec![1, 2, 3, 4, 5, 6] }));
        }
        assert_eq!(read_png(b"no picture"), None);
    }

    #[test]
    fn takes_the_newest_gamescope() {
        let folder = std::env::temp_dir().join(format!("devisio-sockets-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(newest_socket(&folder), None);
        for name in ["gamescope-0", "gamescope-0.lock", "gamescope-1", "gamescope-1-ei", "gamescope-limiter-Xa"] {
            std::fs::write(folder.join(name), "").unwrap();
            std::thread::sleep(Duration::from_millis(12));
        }
        assert_eq!(newest_socket(&folder).as_deref(), Some("gamescope-1"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
