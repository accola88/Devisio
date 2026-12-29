//! Which keys the game uses, from its settings file.

/// The name of a key as in `Chord`, for its number in Windows. `None` for keys that cannot be a hotkey here.
fn name_of(code: u32) -> Option<String> {
    Some(match code {
        // Letters and digits have the number of their character
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(code)?.to_string(),
        0x70..=0x87 => format!("F{}", code - 0x6f),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x2d => "Insert".into(),
        0x2e => "Delete".into(),
        _ => return None,
    })
}

/// Reads lines such as `detonate_mines=68 2`, where the 2 stands for Ctrl. Only the part for the way of moving that the
/// user has counts.
pub fn used_keys(settings: &str) -> Vec<(String, String)> {
    let is_wasd = settings.lines().any(|l| l.trim() == "user_input_mode=wasd");
    let wanted = if is_wasd { "[WASD_ACTION_KEYS]" } else { "[ACTION_KEYS]" };
    let part = settings.lines().map(str::trim).skip_while(|l| *l != wanted).skip(1).take_while(|l| !l.starts_with('['));
    part.filter_map(|line| {
        let (action, keys) = line.split_once('=')?;
        let mut numbers = keys.split_whitespace().map(|n| n.parse::<u32>().ok());
        let key = name_of(numbers.next()??)?;
        let chord = match numbers.next() {
            None => key,
            Some(Some(2)) => format!("Ctrl+{key}"),
            // The other numbers are not known
            Some(_) => return None,
        };
        Some((chord, action.to_owned()))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = "[GENERAL]\r\nuser_input_mode=wasd\r\n[ACTION_KEYS]\r\ndetonate_mines=68\r\n[WASD_ACTION_KEYS]\r\n\
        move_right=68\r\ndetonate_mines=68 2\r\ntake_screenshot=119\r\nuse_bound_skill1=1\r\nskip_encounter_delay=0\r\nodd=65 9\r\n\
        broken=x\r\nuse_dodge_roll=32\r\n[NOTIFICATIONS]\r\nsomething=70\r\n";

    #[test]
    fn reads_the_keys_for_the_way_of_moving() {
        let of = |settings: &str| used_keys(settings).into_iter().map(|(key, action)| format!("{key} {action}")).collect::<Vec<_>>();
        assert_eq!(of(SETTINGS), ["D move_right", "Ctrl+D detonate_mines", "F8 take_screenshot", "Space use_dodge_roll"]);
        assert_eq!(of(&SETTINGS.replace("mode=wasd", "mode=mouse")), ["D detonate_mines"]);
        assert!(of("").is_empty());
    }

    #[test]
    fn names_keys_as_hotkeys_do() {
        for code in (0..256).filter(|code| name_of(*code).is_some()) {
            let name = format!("Alt+{}", name_of(code).unwrap());
            assert_eq!(name.parse::<crate::Chord>().unwrap().to_string(), name);
        }
    }
}
