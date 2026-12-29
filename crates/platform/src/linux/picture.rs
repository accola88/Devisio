//! A picture of the game, taken once for each press of the hotkey.

use crate::{program, Picture};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder, Window};
use x11rb::rust_connection::RustConnection;

/// gamescope writes the file on its own.
const FILE_TIMEOUT: Duration = Duration::from_secs(3);

/// How long gamescope may take to begin with a raw picture. One that does not know them never does.
const RAW_TIMEOUT: Duration = Duration::from_secs(1);
/// After so many failures in a row gamescope cannot do it.
const MOST_TRIES: u8 = 2;
/// A raw picture that did not grow for so long is complete.
const RAW_QUIET: Duration = Duration::from_millis(100);

/// The picture that gamescope got from the game. Reading the X window does not work there: Vulkan programs give their
/// pictures to gamescope directly.
///
/// A raw picture takes a fraction of the time that gamescope needs for a PNG. But it does not tell its own size and
/// layout, so it only counts when it fits the window of the game exactly. Otherwise a PNG follows, and `refused` keeps
/// the size of the window for which that is so and how often in a row, since a busy game can also be too slow once.
pub fn from_gamescope(size: (u16, u16), refused: &mut Option<((u16, u16), u8)>) -> Option<Picture> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let socket = newest_socket(&folder)?;
    let times = refused.filter(|(of, _)| *of == size).map_or(0, |(_, times)| times);
    if times < MOST_TRIES {
        let picture = ask(&folder, &socket, "nv12.bin", |file| read_raw_when_done(file, size));
        if picture.is_some() {
            *refused = None;
            return picture;
        }
        log::info!("no raw picture from gamescope that fits {size:?}, so it makes a PNG");
        *refused = Some((size, times + 1));
    }
    ask(&folder, &socket, "png", read_when_done)
}

fn ask(folder: &Path, socket: &str, kind: &str, read: impl Fn(&Path) -> Option<Picture>) -> Option<Picture> {
    let file = folder.join(format!("devisio-{}.{kind}", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let mut command = Command::new("gamescopectl");
    command.env("GAMESCOPE_WAYLAND_DISPLAY", socket).args(["screenshot".as_ref(), file.as_os_str(), "base_plane_only".as_ref()]);
    let picture = match program::run(&mut command, Vec::new(), FILE_TIMEOUT) {
        Ok(out) if out.status.success() => read(&file),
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

fn read_raw_when_done(file: &Path, (width, height): (u16, u16)) -> Option<Picture> {
    let (width, height) = (usize::from(width), usize::from(height));
    let start = Instant::now();
    let (mut size, mut grew) = (0, start);
    loop {
        std::thread::sleep(Duration::from_millis(4));
        let now = std::fs::metadata(file).map_or(0, |m| m.len());
        if now != size {
            (size, grew) = (now, Instant::now());
            if size >= (width * height * 3 / 2) as u64 {
                if let Some(picture) = read_raw(&std::fs::read(file).ok()?, width, height) {
                    return Some(picture);
                }
            }
        }
        if grew.elapsed() > if size == 0 { RAW_TIMEOUT } else { RAW_QUIET } {
            return None;
        }
    }
}

/// The most that a graphics driver leaves free behind each part of a picture.
const MOST_GAP: usize = 1 << 16;

/// Reads a picture in NV12: the brightness of each pixel, then the colour of each four together. The graphics driver
/// decides how long a line is and where the colours begin. gamescope writes neither down, but it uses the values from 16
/// on, and what lies between the parts is zero. So a wrong guess does not pass for a picture.
fn read_raw(data: &[u8], width: usize, height: usize) -> Option<Picture> {
    if width == 0 || height == 0 {
        return None;
    }
    let is_line = |line: &[u8], used: usize| line[..used].iter().all(|v| *v >= 16) && line[used..].iter().all(|v| *v == 0);
    let mut pitches = [1, 64, 128, 256].map(|step| width.next_multiple_of(step)).to_vec();
    pitches.dedup();
    let pitch = pitches.into_iter().find(|p| data.len() > p * height && data[..p * height].chunks_exact(*p).all(|line| is_line(line, width)))?;

    let (levels, rest) = data.split_at(pitch * height);
    let gap = rest.iter().take(MOST_GAP).position(|v| *v != 0)?;
    let (lines, used) = (height.div_ceil(2), width.next_multiple_of(2));
    let colors = &rest[gap..];
    // The last line can end without its free space
    let end = pitch * (lines - 1) + used;
    let is_whole = used <= pitch && (end..end + 2 * MOST_GAP).contains(&colors.len());
    if !is_whole || !colors[..end].chunks(pitch).all(|line| is_line(line, used)) {
        return None;
    }

    let mut rgb = vec![0; width * height * 3];
    for (y, out) in rgb.chunks_exact_mut(width * 3).enumerate() {
        let (levels, colors) = (&levels[y * pitch..][..width], &colors[y / 2 * pitch..][..used]);
        for ((out, levels), color) in out.chunks_mut(6).zip(levels.chunks(2)).zip(colors.chunks_exact(2)) {
            // BT.601 with the narrow range, in 256ths
            let (blue, red) = (i32::from(color[0]) - 128, i32::from(color[1]) - 128);
            let add = [409 * red, -100 * blue - 208 * red, 516 * blue];
            for (out, level) in out.chunks_exact_mut(3).zip(levels) {
                let level = 298 * (i32::from(*level) - 16) + 128;
                out.iter_mut().zip(add).for_each(|(out, add)| *out = ((level + add) >> 8).clamp(0, 255) as u8);
            }
        }
    }
    Some(Picture { width, height, rgb })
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

    /// A raw picture as a driver could lay it out: the lines and the parts begin at multiples of these.
    fn raw(width: usize, height: usize, line: usize, part: usize) -> Vec<u8> {
        let pitch = width.next_multiple_of(line);
        let mut data = vec![0; (pitch * height).next_multiple_of(part)];
        let start = data.len();
        (0..height).for_each(|y| data[y * pitch..][..width].fill(if y % 4 < 2 { 81 } else { 41 }));
        data.resize((start + pitch * height.div_ceil(2)).next_multiple_of(part), 0);
        for y in 0..height.div_ceil(2) {
            let color = if y % 2 == 0 { [90, 240] } else { [240, 110] };
            data[start + y * pitch..][..width.next_multiple_of(2)].chunks_exact_mut(2).for_each(|c| c.copy_from_slice(&color));
        }
        data
    }

    #[test]
    fn reads_raw_pictures_of_any_driver() {
        for (width, height) in [(1920, 1080), (1366, 768), (3440, 1440), (640, 481)] {
            for (line, part) in [(1, 1), (64, 4096), (128, 1 << 16), (256, 256)] {
                let picture = read_raw(&raw(width, height, line, part), width, height).unwrap();
                assert_eq!((picture.width, picture.height, picture.rgb.len()), (width, height, width * height * 3));
                let at = |x: usize, y: usize| <[u8; 3]>::try_from(&picture.rgb[(y * width + x) * 3..][..3]).unwrap();
                let (red, blue) = (at(width - 1, 1), at(0, 2));
                assert!(red[0] > 250 && red[1] < 5 && red[2] < 5, "{red:?}");
                assert!(blue[0] < 5 && blue[1] < 5 && blue[2] > 250, "{blue:?}");
            }
        }
    }

    #[test]
    fn refuses_raw_pictures_that_do_not_fit() {
        let data = raw(1366, 768, 128, 1 << 16);
        // Not all written yet, of another size, or in another range of values
        assert_eq!(read_raw(&data[..data.len() / 4 * 3], 1366, 768), None);
        for (width, height) in [(1600, 900), (1360, 768), (1366, 760), (768, 1366), (0, 0)] {
            assert_eq!(read_raw(&data, width, height), None, "{width}x{height}");
        }
        assert_eq!(read_raw(&data.iter().map(|v| v.saturating_sub(30)).collect::<Vec<_>>(), 1366, 768), None);
        assert_eq!(read_raw(&[], 1366, 768), None);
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
