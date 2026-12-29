//! The options gamescope was started with.

use crate::Gamescope;

impl Gamescope {
    /// Reads a command line such as `gamescope -W 3840 -H 2160 -f -- %command%`.
    pub(crate) fn read<'a>(args: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        let mut args = args.into_iter().skip_while(|a| a.rsplit('/').next() != Some("gamescope")).skip(1);
        // Only the launch options of Steam can lack it, where other programs come before
        let mut out = Self::default();
        let mut sizes = [None; 4];
        let mut found = false;
        while let Some(arg) = args.next().filter(|a| *a != "--") {
            found = true;
            let (name, joined) = arg.split_once('=').map_or((arg, None), |(n, v)| (n, Some(v)));
            let mut value = || joined.or_else(|| args.next()).unwrap_or_default().to_owned();
            match name {
                "-W" | "--output-width" => sizes[0] = value().parse().ok(),
                "-H" | "--output-height" => sizes[1] = value().parse().ok(),
                "-w" | "--nested-width" => sizes[2] = value().parse().ok(),
                "-h" | "--nested-height" => sizes[3] = value().parse().ok(),
                "-S" | "--scaler" => out.scaler = Some(value()),
                "-F" | "--filter" => out.filter = Some(value()),
                "-f" | "--fullscreen" => out.mode = "fullscreen",
                "-b" | "--borderless" => out.mode = "borderless",
                _ => {}
            }
        }
        let [output_width, output_height, width, height] = sizes;
        out.output = output_width.zip(output_height);
        out.game = width.zip(height);
        (found || out.output.is_some()).then_some(out)
    }
}

/// The options of the gamescope that runs now.
pub fn running() -> Option<Gamescope> {
    let processes = std::fs::read_dir("/proc").ok()?.flatten();
    processes.filter(|p| p.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit())).find_map(|process| {
        let line = std::fs::read(process.path().join("cmdline")).ok()?;
        let line = String::from_utf8_lossy(&line);
        let program = line.split('\0').next()?;
        // Not the shells and scripts that only have it as an argument
        (program.rsplit('/').next() == Some("gamescope")).then(|| Gamescope::read(line.split('\0').filter(|a| !a.is_empty())))?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_launch_options() {
        let read = |line: &str| Gamescope::read(line.split_whitespace());
        let user = read("gamescope -W 3840 -H 2160 -w 3840 -h 2160 -f -- %command%").unwrap();
        assert_eq!((user.output, user.game, user.mode), (Some((3840, 2160)), Some((3840, 2160)), "fullscreen"));
        let other = read("MANGOHUD=1 /usr/bin/gamescope --output-width=1920 -H 1080 -b -S stretch -F fsr -- game -f").unwrap();
        assert_eq!((other.output, other.mode), (Some((1920, 1080)), "borderless"));
        assert_eq!((other.scaler.as_deref(), other.filter.as_deref()), (Some("stretch"), Some("fsr")));
        assert!(read("gamemoderun %command%").is_none());
    }
}
