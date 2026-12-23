//! Icons, 16x16 pixels drawn twice as large. The usual programs have a picture;
//! every other one gets a tile in its category's colour with the two
//! characters Kilobyte's table has for it.
use crate::gfx::{luma, mix, Canvas, Color, Rect};
use crate::look::category_colour;

const PALETTE: &[(char, Color)] = &[
    ('k', 0x1b1726), ('w', 0xffffff), ('g', 0xb9b6c6), ('d', 0x6c6880), ('y', 0xffd35c), ('o', 0xf08a3c), ('r', 0xe0455a), ('b', 0x3f6fe0),
    ('c', 0x46c6d6), ('l', 0xa8e4ee), ('n', 0x5cb85c), ('e', 0x2f7d4a), ('p', 0x9b7bf0), ('m', 0xe0609f), ('t', 0xa8683a), ('s', 0xf4e7c8),
];

const ART: &[(&str, &str)] = &[
    ("folder", "
................
................
.kkkkkk.........
kyyyyyyk........
kyyyyyyykkkkkk..
kyyyyyyyyyyyyyk.
kooooooooooooyk.
kyyyyyyyyyyyyok.
kyyyyyyyyyyyyok.
kyyyyyyyyyyyyok.
kyyyyyyyyyyyyok.
kyyyyyyyyyyyyok.
kyyyyyyyyyyyyok.
koooooooooooook.
.kkkkkkkkkkkkk..
................"),
    ("page", "
..kkkkkkkkk.....
..kwwwwwwwkk....
..kwwwwwwwkgk...
..kwbbbbbwkggk..
..kwwwwwwwkkkkk.
..kwddddddwwwwk.
..kwwwwwwwwwwwk.
..kwdddddddddwk.
..kwwwwwwwwwwwk.
..kwddddddddwwk.
..kwwwwwwwwwwwk.
..kwdddddddwwwk.
..kwwwwwwwwwwwk.
..kwwwwwwwwwwwk.
..kkkkkkkkkkkkk.
................"),
    ("table", "
................
.kkkkkkkkkkkkkk.
.keeeeeeeeeeeek.
.kennnennnnnnek.
.keeeeeeeeeeeek.
.knwwwkwwwkwwwk.
.knwwwkwddkwwwk.
.kkkkkkkkkkkkkk.
.knwwwkwwwkwwwk.
.knwddkwwwkwddk.
.kkkkkkkkkkkkkk.
.knwwwkwwwkyyyk.
.knwwwkwddkyyyk.
.kkkkkkkkkkkkkk.
................
................"),
    ("globe", "
.....kkkkkk.....
...kkccnnccckk..
..kccnnnnccccck.
.kcccnnnnnccccck
.kccccnnnncnnnck
kcccccnnccnnnnck
klcccccnccnnnnnk
klccccccccnnnnnk
klcccnnccccnnnck
klccnnnnccccnnck
klccnnnnncccccck
.klccnnnnccccck.
.kllcnnncccccck.
..kllcnncccckk..
...kkllcccck....
.....kkkkkk....."),
    ("mail", "
................
................
kkkkkkkkkkkkkkkk
kswwwwwwwwwwwwsk
kwswwwwwwwwwwswk
kwwswwwwwwwwswwk
kwwwswwrrwwswwwk
kwwwwsrrrrswwwwk
kwwwswsrrswswwwk
kwwswwwsswwwswwk
kwswwwwwwwwwwswk
kswwwwwwwwwwwwsk
kkkkkkkkkkkkkkkk
................
................
................"),
    ("terminal", "
................
kkkkkkkkkkkkkkkk
kggggggggggggggk
kgkkkkkkkkkkkkgk
kgknkkkkkkkkkkgk
kgkknkkkkkkkkkgk
kgkkknkkkkkkkkgk
kgkknkkkkkkkkkgk
kgknkknnnnkkkkgk
kgkkkkkkkkkkkkgk
kgkkkkkkkkkkkkgk
kggggggggggggggk
kddddddddddrrddk
kkkkkkkkkkkkkkkk
...kggggggggk...
..kkkkkkkkkkkk.."),
    ("settings", "
......kkkk......
..kk..kggk..kk..
.kggkkkggkkkggk.
.kgggggggggggdk.
..kggggggggggk..
..kgggkkkkggdk..
kkgggkp..kggdkkk
kgggkp....kgggdk
kgggkp....kgggdk
kkggkpp...kggdkk
..kgggkkkkggdk..
..kggggggggddk..
.kgggggggggggdk.
.kggkkkggkkkddk.
..kk..kddk..kk..
......kkkk......"),
    ("trash", "
.....kkkkk......
....kgggggk.....
.kkkkkkkkkkkkk..
kgggggggggggggk.
kdddddddddddddk.
.kkkkkkkkkkkkk..
.kggdggdggdggk..
.kggdggdggdggk..
.kggdggdggdggk..
.kggdggdggdggk..
.kggdggdggdggk..
.kggdggdggdggk..
.kggdggdggdggk..
.kddddddddddk...
..kkkkkkkkkk....
................"),
    ("music", "
.......kkkkkkkk.
......kmmmmmmmmk
......kmmmmmmmmk
......kmkkkkkkmk
......kmk....kmk
......kmk....kmk
......kmk....kmk
......kmk....kmk
......kmk....kmk
..kkkkkmk.kkkkmk
.kmmmmmmkkmmmmmk
kmmwmmmmkmmwmmmk
kmwmmmmmkmwmmmmk
kmmmmmmkkmmmmmmk
.kkmmmk..kkmmmk.
...kkk.....kkk.."),
    ("video", "
................
kkkkkkkkkkkkkkkk
kwkkwkkwkkwkkwkk
kkkkkkkkkkkkkkkk
kbbbbbbbbbbbbbbk
kbbbbbwbbbbbbbbk
kbbbbbwwwbbbbbbk
kbbbbbwwwwwbbbbk
kbbbbbwwwwwbbbbk
kbbbbbwwwbbbbbbk
kbbbbbwbbbbbbbbk
kbbbbbbbbbbbbbbk
kkkkkkkkkkkkkkkk
kwkkwkkwkkwkkwkk
kkkkkkkkkkkkkkkk
................"),
    ("picture", "
................
kkkkkkkkkkkkkkkk
kttttttttttttttk
ktllllllllllllyk
ktlllllllllyyltk
ktllllllllyyyytk
ktlllllllllyyltk
ktlllnlllllllltk
ktllnnnllllnlltk
ktlnnnnnllnnnltk
ktnnnnnnnnnnnntk
ktnnneennnneennk
kteeeeeeeeeeeetk
kttttttttttttttk
kkkkkkkkkkkkkkkk
................"),
    ("palette", "
.....kkkkkkk....
...kkssssssskk..
..kssrrssbbsssk.
.kssrrrssbbbsssk
.kssrrsssbbssssk
ksssssssssssnnsk
ksyyssssssssnnsk
kyyyyssssssssssk
ksyyssssskkkksk.
kssssssskk..kk..
kssmmssssk......
.kssmmssssk.....
.kssssssssk.....
..kssssssk......
...kkkkkk.......
................"),
    ("gauge", "
................
kkkkkkkkkkkkkkkk
kkkkkkkkkkkkkkkk
kkkkkkkkkkkkrkkk
kkkkkkkkkkkkrkkk
kkkkkyykkkkorkkk
kkkkyykykkkokkkk
kkkkykkykkokkkkk
kknnkkkkyykkkkkk
kknkkkkkykkkkkkk
knkkkkkkkkkkkkkk
kkkkkkkkkkkkkkkk
kkkkkkkkkkkkkkkk
....kddddddk....
..kkddddddddkk..
..kkkkkkkkkkkk.."),
    ("help", "
.....kkkkkk.....
...kkppppppkk...
..kppppppppppk..
.kpppwwwwwppppk.
.kppwwpppwwpppk.
kpppwwpppwwppppk
kppppppppwwppppk
kpppppppwwpppppk
kppppppwwppppppk
kppppppwwppppppk
kppppppppppppppk
.kpppppwwpppppk.
.kpppppwwpppppk.
..kppppppppppk..
...kkppppppkk...
.....kkkkkk....."),
    ("game", "
................
................
................
...kkkkkkkkkk...
..kddddddddddk..
.kdddddddddrrdk.
kddwwddddddrrddk
kdwwwwddnnddyydk
kdwwwwddnnddyydk
kddwwddddddbbddk
kdddddddddddbddk
kdddkkkkkkkkdddk
kddk........kddk
.kk..........kk.
................
................"),
    ("chat", "
.kkkkkkkkkkk....
kcccccccccccck..
kcwwwwwwwwwcck..
kccccccccccccck.
kcwwwwwwccccck..
kccccccccccccck.
kccccccckkkkkkkk
.kkcckkkyyyyyyyk
..kckkyyyyyyyyyk
..kk.kykykykyyyk
..k..kyyyyyyyyyk
.....kyyyyyyyyyk
......kkkkkkyyk.
...........kyk..
............kk..
................"),
    ("find", "
....kkkkk.......
..kkgggggkk.....
.kgglllllggk....
.kglwlllllgk....
kglwllllllllgk..
kgllllllllllgk..
kgllllllllllgk..
kgllllllllllgk..
.kglllllllgk....
.kggllllllggk...
..kkgggggkkttk..
....kkkkk.kttok.
...........kttok
............kttk
.............kk.
................"),
    ("lock", "
................
.....kkkkkk.....
....kggggggk....
...kggkkkkggk...
...kgk....kgk...
...kgk....kgk...
..kkkkkkkkkkkk..
.kyyyyyyyyyyyyk.
.kyyyyykkyyyyyk.
.kyyyykkkkyyyyk.
.kyyyyykkyyyyyk.
.kyyyyykkyyyyyk.
.kyyyyyyyyyyyyk.
.kooooooooooook.
..kkkkkkkkkkkk..
................"),
    ("power", "
................
.......kk.......
......krrk......
...kk.krrk.kk...
..krrkkrrkkrrk..
.krrk.krrk.krrk.
.krrk.krrk.krrk.
krrk..krrk..krrk
krrk...kk...krrk
krrk........krrk
.krrk......krrk.
.krrrk....krrrk.
..krrrkkkkrrrk..
...krrrrrrrrk...
....kkrrrrkk....
......kkkk......"),
];

/// Which picture a program has.
fn art_for(id: &str) -> Option<&'static str> {
    Some(match id {
        "Files" | "mb:files" | "dir" => "folder",
        "Editor" | "file" => "page",
        "Spreadsheet" => "table",
        "Web" => "globe",
        "Mail" => "mail",
        "Terminal" => "terminal",
        "Settings" | "mb:looks" => "settings",
        "Trash" => "trash",
        "Music" | "audio" => "music",
        "Video" | "video" => "video",
        "Pictures" | "mb:view" | "image" => "picture",
        "mb:paint" => "palette",
        "mb:monitor" => "gauge",
        "Help" => "help",
        "games" => "game",
        "Chat" => "chat",
        "Find" => "find",
        "Lock" => "lock",
        "Shutdown" => "power",
        _ => return None,
    })
}

/// Draw the program's icon with pixels `n` times as large (16n x 16n).
pub fn draw(c: &mut Canvas, x: i32, y: i32, n: i32, id: &str, sign: &str, cat: &str) {
    if let Some((_, art)) = art_for(id).and_then(|a| ART.iter().find(|(k, _)| *k == a)) {
        for (row, l) in art.trim_start_matches('\n').lines().enumerate() {
            for (col, ch) in l.chars().take(16).enumerate() {
                if let Some((_, p)) = PALETTE.iter().find(|p| p.0 == ch) {
                    c.fill(Rect::new(x + col as i32 * n, y + row as i32 * n, n, n), *p);
                }
            }
        }
        return;
    }
    // A tile: two characters of the console font.
    let bg = category_colour(cat);
    let ink = if luma(bg) > 120 { 0x1b1726 } else { 0xffffff };
    let r = Rect::new(x, y, 16 * n, 16 * n);
    let step = |c: &mut Canvas, r: Rect, p: Color| {
        c.fill(Rect::new(r.x + n, r.y, r.w - 2 * n, r.h), p);
        c.fill(Rect::new(r.x, r.y + n, r.w, r.h - 2 * n), p);
    };
    step(c, r, 0x1b1726);
    c.fill(r.inset(n), bg);
    c.fill(Rect::new(x + n, y + n, 14 * n, n), mix(bg, 0xffffff, 110));
    c.fill(Rect::new(x + n, y + 14 * n, 14 * n, n), mix(bg, 0, 70));
    for (i, ch) in sign.chars().take(2).enumerate() {
        let g = crate::font::Vga::get().glyph(ch);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..8 {
                if bits >> (7 - col) & 1 == 1 {
                    let (px, py) = (i as i32 * 8 + col, row as i32);
                    if (1..15).contains(&px) && (1..15).contains(&py) {
                        c.fill(Rect::new(x + px * n, y + py * n, n, n), ink);
                    }
                }
            }
        }
    }
}

/// Megabyte's sign: an M of blocks.
pub fn logo(c: &mut Canvas, x: i32, y: i32, n: i32, colours: [Color; 2]) {
    for (row, l) in ["##...##", "###.###", "#######", "##.#.##", "##...##", "##...##"].iter().enumerate() {
        for (col, ch) in l.chars().enumerate() {
            if ch == '#' {
                let r = Rect::new(x + col as i32 * n, y + row as i32 * n, n, n);
                c.fill(r, colours[(row > 2) as usize]);
                if n > 3 {
                    c.fill(Rect::new(r.x, r.y, n, 1), mix(colours[(row > 2) as usize], 0xffffff, 90));
                }
            }
        }
    }
}

/// What kind of file this is, by its name: the icon's id.
pub fn file_kind(name: &str, dir: bool) -> &'static str {
    if dir {
        return "dir";
    }
    match name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref() {
        Some("png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff") => "image",
        Some("mp3" | "ogg" | "flac" | "wav" | "m4a" | "opus" | "m3u") => "audio",
        Some("mp4" | "mkv" | "avi" | "mov" | "webm" | "mpg" | "mpeg") => "video",
        Some("sc" | "csv" | "xlsx" | "ods") => "Spreadsheet",
        Some("html" | "htm") => "Web",
        _ => "file",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_art_is_in_order() {
        for (name, art) in ART {
            let rows: Vec<&str> = art.trim_start_matches('\n').lines().collect();
            assert_eq!(rows.len(), 16, "{}", name);
            for (i, r) in rows.iter().enumerate() {
                assert!(r.len() == 16, "{} row {}: {} wide", name, i, r.len());
                assert!(r.chars().all(|c| c == '.' || PALETTE.iter().any(|p| p.0 == c)), "{} row {}", name, i);
            }
        }
    }

    #[test]
    fn every_icon_stays_in_its_place() {
        for id in ["Files", "Nothing", "mb:paint"] {
            let mut c = Canvas::new(48, 48);
            draw(&mut c, 8, 8, 2, id, "Ω█", "games");
            assert!(c.px.iter().any(|p| *p != 0));
            for i in 0..48 {
                assert_eq!((c.get(i, 7), c.get(i, 40), c.get(7, i), c.get(40, i)), (0, 0, 0, 0));
            }
        }
    }
}
