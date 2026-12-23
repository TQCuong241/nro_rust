use std::{collections::HashMap, sync::OnceLock};

const ARCHIVE: &[u8] = include_bytes!("../bootstrap/client-shell.bin");
static ENTRIES: OnceLock<HashMap<&'static str, &'static [u8]>> = OnceLock::new();

pub fn get(name: &str) -> Option<&'static [u8]> {
    let entries = ENTRIES.get_or_init(|| {
        assert_eq!(&ARCHIVE[..5], b"CBRS1");
        let count = u16::from_be_bytes(ARCHIVE[5..7].try_into().unwrap());
        let mut offset = 7;
        let mut entries = HashMap::new();
        for _ in 0..count {
            let length = usize::from(u16::from_be_bytes(
                ARCHIVE[offset..offset + 2].try_into().unwrap(),
            ));
            offset += 2;
            let name = std::str::from_utf8(&ARCHIVE[offset..offset + length]).unwrap();
            offset += length;
            let size = u32::from_be_bytes(ARCHIVE[offset..offset + 4].try_into().unwrap()) as usize;
            offset += 4;
            entries.insert(name, &ARCHIVE[offset..offset + size]);
            offset += size;
        }
        assert_eq!(offset, ARCHIVE.len());
        entries
    });
    entries.get(name.to_ascii_lowercase().as_str()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_shell_contains_fonts_original_controls_and_creation_rooms_not_game_data() {
        for zoom in 1..=4 {
            for name in [
                "mainImage/logo1",
                "mainImage/myTexture2dimgPopup",
                "mainImage/myTexture2dimgPopup2",
                "mainImage/myTexture2dbd3",
                "mainImage/myTexture2dbong",
                "mainImage/myTexture2dtf",
                "mainImage/myTexture2dbtMenu1",
                "mainImage/myTexture2dbtMenu2",
                "mainImage/myTexture2dbtX",
                "mainImage/myTexture2dimgMoney",
                "mainImage/myTexture2dimgDiamond",
                "mainImage/luongkhoa",
                "mainImage/myTexture2dup",
                "mainImage/myTexture2ddown",
                "mainImage/myTexture2dmobHP",
                "mainImage/myTexture2dstat",
                "mainImage/myTexture2dbd2",
                "mainImage/myTexture2darrow3",
                "mainImage/myTexture2df",
                "mainImage/myTexture2dgoc1",
                "mainImage/myTexture2dgoc2",
                "mainImage/myTexture2dgoc3",
                "mainImage/myTexture2dgoc4",
                "mainImage/myTexture2dgoc5",
                "mainImage/myTexture2dgoc6",
                "mainImage/myTexture2dlineColor00",
                "mainImage/myTexture2dlineColor01",
                "mainImage/myTexture2dlineColor02",
                "mainImage/myTexture2dlineColor20",
                "mainImage/myTexture2dlineColor21",
                "mainImage/myTexture2dlineColor22",
                "mainImage/star",
                "mainImage/starE",
                "mainImage/star8",
                "mainImage/o_0",
                "mainImage/o_1",
                "mainImage/o_2",
                "mainImage/o_3",
            ] {
                let bytes = get(&format!("res/x{zoom}/{name}.png")).unwrap();
                assert!(image::load_from_memory(bytes).is_ok(), "{name} x{zoom}");
            }
        }
        assert!(get("font/chelthm.ttf").is_some());
        for planet in 0..3 {
            let map = get(&format!("res/x1/img/map{planet}.png")).unwrap();
            assert!(image::load_from_memory(map).is_ok());
        }
        assert_eq!(get("font/x2/barmeneb.size"), Some(b"19".as_slice()));
        assert_eq!(get("font/x4/chelthm.size"), Some(b"34".as_slice()));
        assert!(get("mymap/39.bytes").is_some());
        assert!(get("res/x2/Big0").is_none());
        assert!(get("res/x2/b03").is_none());
        for zoom in 1..=4 {
            for number in [1, 2] {
                let bytes = get(&format!("res/x{zoom}/mainimage/accountbtn{number}.png")).unwrap();
                let image = image::load_from_memory(bytes).unwrap();
                assert_eq!((image.width(), image.height()), (96 * zoom, 24 * zoom));
            }
        }
        for zoom in 1..=4 {
            for effect in 9..=28 {
                let bytes = get(&format!("res/x{zoom}/e/e_{effect}.png")).unwrap();
                assert!(image::load_from_memory(bytes).is_ok());
            }
        }
    }

    #[test]
    fn login_backgrounds_are_available_before_connecting_or_downloading_resources() {
        for zoom in 2..=4 {
            for background in [0, 1, 2, 3, 4, 7, 8] {
                let layers = match background {
                    2 => 5,
                    3 => 3,
                    _ => 4,
                };
                for layer in 0..layers {
                    let name = format!("res/x{zoom}/bg/b{background}{layer}.png");
                    let bytes = get(&name).unwrap_or_else(|| panic!("missing {name}"));
                    let image = image::load_from_memory(bytes).expect("original PNG background");
                    assert!(image.width() > 0 && image.height() > 0, "{name}");
                }
            }
            assert!(get(&format!("res/x{zoom}/bg/b63.png")).is_some());
        }
    }
}
