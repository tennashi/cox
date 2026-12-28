//! A key pressed with the modifiers held, as an agent names it to press
//! it in a window of the Mac: coxd refuses a name that is no key's before
//! it asks the window, which posts the stroke to the window's app.

/// A key pressed with the modifiers held, as Return, or Command-A.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each modifier is held or not, as the event's flags say"
)]
pub struct Stroke {
    /// The key's virtual key code, as the Mac's keyboards have it.
    pub code: u16,
    pub command: bool,
    pub shift: bool,
    pub option: bool,
    pub control: bool,
}

impl Stroke {
    /// The stroke `said` names: a key's name, after the modifiers held,
    /// each with a `+`, as `Enter`, `cmd+a` or `cmd+shift+z`.
    ///
    /// # Errors
    ///
    /// When a name is no key's or modifier's: says which.
    pub fn parse(said: &str) -> Result<Self, String> {
        let mut stroke = Self::default();
        let mut names: Vec<&str> = said.split('+').map(str::trim).collect();
        let key = names.pop().filter(|key| !key.is_empty());
        for name in names {
            match name.to_ascii_lowercase().as_str() {
                "cmd" | "command" | "meta" | "super" => stroke.command = true,
                "shift" => stroke.shift = true,
                "alt" | "opt" | "option" => stroke.option = true,
                "ctrl" | "control" => stroke.control = true,
                _ => return Err(format!("no modifier {name:?}: cmd, shift, option or ctrl")),
            }
        }
        let key = key.ok_or_else(|| format!("no key in {said:?}"))?;
        stroke.code = key_code(key).ok_or_else(|| format!("no key {key:?}"))?;
        Ok(stroke)
    }
}

/// The keys that type a character, with their virtual key codes, as the
/// Mac's keyboards with the US layout have them.
#[rustfmt::skip]
const CHARACTER_KEYS: [(char, u16); 48] = [
    ('a', 0), ('s', 1), ('d', 2), ('f', 3), ('h', 4), ('g', 5), ('z', 6), ('x', 7),
    ('c', 8), ('v', 9), ('b', 11), ('q', 12), ('w', 13), ('e', 14), ('r', 15), ('y', 16),
    ('t', 17), ('1', 18), ('2', 19), ('3', 20), ('4', 21), ('6', 22), ('5', 23), ('=', 24),
    ('9', 25), ('7', 26), ('-', 27), ('8', 28), ('0', 29), (']', 30), ('o', 31), ('u', 32),
    ('[', 33), ('i', 34), ('p', 35), ('l', 37), ('j', 38), ('\'', 39), ('k', 40), (';', 41),
    ('\\', 42), (',', 43), ('/', 44), ('n', 45), ('m', 46), ('.', 47), ('`', 50), (' ', 49),
];

/// The virtual key code of the key `name`: a letter, a digit, a mark, or
/// a key's name, as `Enter`.
fn key_code(name: &str) -> Option<u16> {
    let lower = name.to_ascii_lowercase();
    let mut characters = lower.chars();
    if let (Some(character), None) = (characters.next(), characters.next()) {
        return CHARACTER_KEYS
            .iter()
            .find_map(|&(key, code)| (key == character).then_some(code));
    }
    Some(match lower.as_str() {
        "enter" | "return" => 36,
        "tab" => 48,
        "space" => 49,
        "backspace" => 51,
        "escape" | "esc" => 53,
        "delete" | "forwarddelete" => 117,
        "home" => 115,
        "end" => 119,
        "pageup" => 116,
        "pagedown" => 121,
        "left" | "arrowleft" => 123,
        "right" | "arrowright" => 124,
        "down" | "arrowdown" => 125,
        "up" | "arrowup" => 126,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        "f12" => 111,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_key_with_its_modifiers() {
        let undo = Stroke::parse("cmd+shift+z").unwrap();
        assert_eq!(
            undo,
            Stroke {
                code: 6,
                command: true,
                shift: true,
                ..Stroke::default()
            }
        );
        assert_eq!(Stroke::parse("Enter").unwrap().code, 36);
        assert_eq!(Stroke::parse("ctrl+A").unwrap().code, 0);
        assert_eq!(Stroke::parse("b").unwrap().code, 11);
        assert_eq!(Stroke::parse("l").unwrap().code, 37);
        assert_eq!(Stroke::parse(".").unwrap().code, 47);
        assert_eq!(Stroke::parse("0").unwrap().code, 29);
        assert_eq!(Stroke::parse("ArrowDown").unwrap().code, 125);
        assert!(Stroke::parse("hyper+a").is_err());
        assert!(Stroke::parse("cmd+").is_err());
        assert!(Stroke::parse("nokey").is_err());
    }
}
