//! Icons, 16x16 pixels drawn twice as large. The usual programs have a picture;
//! every other one gets a tile in its category's colour with the two
//! characters Kilobyte's table has for it.
use crate::gfx::{luma, mix, modern, Canvas, Color, Rect};
use crate::look::category_colour;
use crate::vector::{coverage, oval, over, svg, Img};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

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

/// The others are made of boxes ("colour x y w h") and discs ("colour x y
/// radius"), one on the other; a dot takes away. The outline comes by itself.
const SHAPES: &[(&str, &str)] = &[
    ("browser", "d1 1 14 13;l2 4 12 9;r2 2 1 1;y4 2 1 1;n6 2 1 1;b8 8.5 4;c5 6 3 2;n6 7 3 2;n9 9 2 2;c9 6 2 1"),
    ("xwin", "d1 2 14 12;b2 3 12 2;w2 5 12 8;r12 3 1 1;m4 7 4 4;c9 7 3 1;c9 9 3 1"),
    ("feeds", "o2 2 12 12;w4 10 2 2;w4 7 2 1;w6 8 1 1;w7 9 1 1;w8 10 1 2;w4 4 3 1;w7 5 1 1;w8 6 1 1;w9 7 1 1;w10 8 1 1;w11 9 1 3"),
    ("bbs", "g2 2 12 9;k3 3 10 7;n4 4 4 1;n4 6 6 1;n4 8 3 1;y8 8 1 1;d6 11 4 2;g4 13 8 1"),
    ("server", "d3 1 10 14;g4 2 8 3;k5 3 4 1;g4 6 8 3;k5 7 4 1;n10 3 1 1;n10 7 1 1;g4 10 8 3;k5 11 4 1;y10 11 1 1"),
    ("bubbles", "c1 2 9 6;c3 8 2 2;w3 4 5 1;m6 7 9 5;m11 12 2 2;w8 9 5 1"),
    ("play", "r1 3 14 10;w6 5 2 6;w8 6 2 4;w10 7 1 2"),
    ("hourglass", "t3 1 10 2;t3 13 10 2;l4 3 8 3;l5 6 6 1;l7 7 2 2;l5 9 6 1;l4 10 8 3;y5 4 6 2;y7 6 2 4;y5 11 6 2"),
    ("netfolder", "y2 1 6 2;y2 3 12 6;o2 8 12 1;d7 10 2 2;d2 12 12 2;n7 11 2 3"),
    ("remote", "b2 2 12 9;l3 3 10 7;b4 6 4 1;b8 4 1 5;b9 5 1 3;b10 6 1 1;d6 11 4 2;g4 13 8 1"),
    ("office", "g4 1 8 14;b5 3 2 2;b9 3 2 2;b5 6 2 2;b9 6 2 2;b5 9 2 2;b9 9 2 2;t7 12 2 3"),
    ("camera", "d1 4 14 9;d5 2 6 2;g8 8.5 4;b8 8.5 3;l6 7 2 1;r12 5 1 1"),
    ("mic", "p6 1 4 8;m6 2 1 6;g4 6 1 4;g11 6 1 4;g5 10 6 1;g7 11 2 2;g5 13 6 1"),
    ("disc", "g8 8 7;w8 8 6;l3 5 4 2;m9 9 4 2;g8 8 2.4;k7 7 2 2"),
    ("speaker", "g2 6 3 4;w5 5 1 6;w6 4 1 8;w7 3 1 10;w8 2 1 12;y10 6 1 4;y12 4 1 8;y14 2 1 12"),
    ("ascii", "d1 1 14 14;k2 2 12 12;n6 4 4 2;n4 6 3 6;n9 6 3 6;n7 8 2 2"),
    ("today", "w2 3 12 11;r2 2 12 3;k4 1 1 3;k11 1 1 3;o8 9.5 3.6;y8 9.5 2.6"),
    ("note", "y2 2 12 12;o2 2 12 2;t4 6 8 1;t4 8 7 1;t4 10 8 1;s11 11 3 3"),
    ("book", "r2 2 12 11;w4 12 10 2;r2 2 2 12;y7 4 3 1;y6 5 1 4;y10 5 1 4;y7 7 3 1"),
    ("globebook", "e2 1 12 12;w4 12 10 2;e2 1 2 13;c9 6.5 3.6;n7 4 2 2;n9 7 2 2"),
    ("calculator", "d2 1 12 14;l4 3 8 3;w4 8 2 2;w7 8 2 2;o10 8 2 2;w4 11 2 2;w7 11 2 2;o10 11 2 2"),
    ("calendar", "w2 3 12 11;r2 2 12 3;k4 1 1 3;k11 1 1 3;k4 7 3 1;k6 8 1 1;k5 9 2 1;k6 10 1 1;k4 11 3 1;k10 7 1 5;k9 8 1 1"),
    ("clock", "b8 8 7;w8 8 5.5;k7 4 2 5;k9 8 2 1;r8 8 1.1"),
    ("cards", "w4 1 8 5;s3 4 10 4;o1 7 14 7;t1 12 14 2;w5 8 6 3;d6 9 4 1"),
    ("battery", "g1 4 12 8;k2 5 10 6;n3 6 2 4;n6 6 2 4;n9 6 2 4;g13 6 2 4"),
    ("omega", "w1 1 14 14;p5 3 6 2;p3 5 2 5;p11 5 2 5;p5 10 2 1;p9 10 2 1;p3 11 4 2;p9 11 4 2"),
    ("printer", "w4 1 8 5;g1 5 14 7;d1 8 14 2;w4 9 8 5;d5 11 6 1;n11 6 2 1"),
    ("stick", "g5 1 6 4;k6 2 1 1;k9 2 1 1;b4 5 8 10;l5 6 1 7;w7 8 2 4;w6 9 4 1"),
    ("safe", "d1 2 14 12;g2 3 12 10;d8 8 3.6;w8 8 2.4;k7 7 2 2;k2 14 2 1;k12 14 2 1"),
    ("fan", "g8 8 7;k8 8 6;c7 2 3 4;c10 7 4 3;c6 10 3 4;c2 6 4 3;w7 7 2 2"),
    ("keyboard", "g1 4 14 9;w2 5 2 2;w5 5 2 2;w8 5 2 2;w11 5 3 2;w2 8 3 1;w6 8 2 1;w9 8 2 1;w12 8 2 1;w4 10 8 2"),
    ("sync", "n3 2 8 2;n11 2 2 5;n9 6 6 1;n10 7 4 1;n11 8 2 1;b5 12 8 2;b3 9 2 5;b1 9 6 1;b2 8 4 1;b3 7 2 1"),
    ("dos", "g1 2 14 12;k2 4 12 9;b2 3 12 1;w3 6 3 1;w3 7 1 3;w3 10 3 1;w7 7 1 1;w7 9 1 1;w9 6 1 1;w10 7 1 2;w11 9 1 2"),
    ("glass", "l4 1 8 2;r4 3 8 4;r5 7 6 1;l7 8 2 4;l5 12 6 2"),
    ("bag", "g5 1 6 1;g5 2 1 4;g10 2 1 4;m2 5 12 9;p2 12 12 2;w7 7 2 4;w6 8 4 2"),
    ("moon", "g1 1 14 11;k2 2 12 9;y8 6.5 3.4;k9.5 5.5 2.8;w4 4 1 1;w11 8 1 1;w4 8 1 1;d6 12 4 1;g4 13 8 1"),
    ("bomb", "d7 9 5.6;w4 6 2 2;d9 2 3 3;t11 2 2 1;t12 1 2 2;y13 1 2 1;o14 2 1 1"),
    ("spade", "g1 1 8 11;r3 3 3 3;w5 3 9 12;k9 5 2 1;k8 6 4 2;k7 8 6 2;k9 10 2 2;k8 12 4 1"),
    ("stones", "e1 1 14 14;n2 2 12 12;w5 5 2.6;k11 5 2.6;k5 11 2.6;w11 11 2.6"),
    ("pawn", "s8 4.5 2.9;s6 6 4 5;s5 10 6 2;s3 12 10 2;t3 13 10 1"),
    ("nine", "w1 1 14 14;k5 1 1 14;k10 1 1 14;k1 5 14 1;k1 10 14 1;b2 2 2 2;r7 7 2 2;n12 12 2 2;b12 2 2 2;p2 12 2 2"),
    ("openbook", "t1 3 14 11;w2 2 5 11;w9 2 5 11;g7 3 2 11;d3 4 3 1;d3 6 3 1;d3 8 3 1;d10 4 3 1;d10 6 3 1;d10 8 3 1"),
    ("buggy", "r1 7 14 3;r4 5 4 2;w8 3 4 4;l9 4 3 3;k4 11.5 2.6;k12 11.5 2.6;g3 11 2 1;g11 11 2 1"),
    ("snake", "n2 12 9 2;n9 8 2 6;n4 8 7 2;n4 3 2 7;n4 2 8 3;k10 3 1 1;r12 3 2 1"),
    ("robot", "r7 1 2 2;g3 3 10 6;k5 5 2 2;k9 5 2 2;d4 9 8 5;c6 10 4 2;g2 10 2 3;g12 10 2 3;d5 14 2 1;d9 14 2 1"),
    ("gallows", "t2 13 9 2;t4 1 2 13;t4 1 8 2;g11 3 1 2;s11.5 6.5 1.8;b11 8 1 4;b10 12 1 2;b12 12 1 2"),
    ("compass", "t8 8 7;s8 8 5.7;r7 3 2 5;b7 8 2 5;k7 7 2 2"),
    ("cloud", "w5 5.5 3.1;w9 4.5 3.6;w12 6.5 2.5;w3 6 10 3;b4 11 1 3;b8 10 1 3;b12 11 1 3;b6 13 1 2;b10 13 1 2"),
    ("worm", "m1 3 8 3;m7 3 3 8;m7 9 8 3;p1 5 6 1;p7 11 8 1;k2 4 1 1"),
    ("xwindow", "g1 2 14 12;b1 2 14 3;w2 6 12 7;k5 6 1 1;k6 7 1 1;k7 8 2 2;k6 10 1 1;k5 11 1 1;k9 10 1 1;k10 11 1 1;k9 7 1 1;k10 6 1 1"),
    ("users", "s5 4.5 2.7;b1 8 7 6;s11 5.5 2.6;n8 9 7 5"),
    ("again", "n8 8.5 6.4;.8 8.5 3.8;.9 1 7 7;n9 1 1 7;n10 2 1 5;n11 3 1 3;n12 4 1 1"),
    ("install", "d1 9 14 5;g2 10 12 3;n11 11 2 1;c7 1 2 5;c5 5 6 1;c6 6 4 1;c7 7 2 1"),
    ("info", "b8 8 7;w7 3 2 2;w7 6 2 6;w6 6 1 1;w6 12 4 1"),
    ("add", "n8 8 7;w7 4 2 8;w4 7 8 2"),
    ("wifi", "b8 8 7.4;w4 5 8 1;w3 6 1 1;w12 6 1 1;w6 8 4 1;w5 9 1 1;w10 9 1 1;w7 11 2 2"),
    ("hotspot", "n8 8 7.4;w7 7 2 6;w7 6 2 2;w5 5 1 4;w10 5 1 4;w3 4 1 6;w12 4 1 6"),
    ("bluetooth", "b4 1 8 14;b3 2 10 12;w7 3 1 10;w8 4 1 1;w9 5 1 1;w8 6 1 1;w8 9 1 1;w9 10 1 1;w8 11 1 1;w6 7 1 2;w5 6 1 1;w5 9 1 1;w4 5 1 1;w4 10 1 1"),
    ("netstate", "b2 1 5 4;b9 1 5 4;b5 11 6 4;g4 5 1 3;g11 5 1 3;g4 7 8 1;g7 8 2 3;l3 2 3 2;l10 2 3 2;l6 12 4 2"),
    ("key", "y5 5.5 4;k5 5.5 1.6;y8 5 7 2;y12 7 1 2;y14 7 1 3;o8 7 7 1"),
    ("fresh", "b8 8 7;w7 3 2 5;w5 7 6 1;w6 8 4 1;w7 9 2 1;w4 11 8 2"),
    ("access", "p8 8 7;w8 4 1.6;w4 6 8 1;w7 7 2 3;w6 10 1 3;w9 10 1 3"),
    ("door", "t4 1 8 14;s5 2 6 13;y9 8 1 1;d2 14 12 1"),
    ("photo", "t1 2 14 12;l2 3 12 10;y11 5.5 1.7;n2 9 5 4;e5 7 5 6;n9 10 5 3"),
    ("bigger", "b1 2 14 10;w2 3 12 8;k4 5 1 5;k5 4 2 1;k7 5 1 5;k5 7 2 1;k10 6 1 4;k11 6 1 1;k12 7 1 3;g6 12 4 2"),
    ("welcome", "o8 8 7;y8 8 5.6;k5 6 2 2;k9 6 2 2;k5 10 6 1;k4 9 1 1;k11 9 1 1"),
    ("shop", "n2 5 12 10;e2 13 12 2;w5 2 1 4;w10 2 1 4;w6 1 4 1;w7 7 2 4;w5 9 6 1;w6 10 4 1"),
    ("sticky", "y1 1 14 14;o1 1 14 2;s10 10 5 5;t4 5 8 1;t4 7 8 1;t4 9 5 1"),
    ("pairs", "r1 3 8 11;w2 4 6 9;r4 7 2 2;b7 1 8 11;w8 2 6 9;b10 5 2 2"),
    ("four", "b1 1 14 14;y4.5 4.5 2;r11.5 4.5 2;r4.5 11.5 2;y11.5 11.5 2;l8 4.5 1;l8 11.5 1"),
    ("family", "s5 4 2.5;s11.5 5 2;b1 7 8 8;m9 8 6 7;g5 7 1 2"),
    ("todo", "w2 1 12 14;n4 3 2 2;d8 3 5 1;n4 7 2 2;d8 7 5 1;o4 11 2 2;d8 11 4 1"),
    ("journal", "t2 1 12 14;s4 2 9 12;r4 1 1 14;m7 5 2 2;m9 5 2 2;m7 6 4 2;m8 8 2 1;d6 11 5 1"),
    ("weather", "y11 5 3.4;y11 0 1 1;y15 5 1 1;w5 8 2.8;w9 8.5 3.2;w12.5 10 2.2;w3 9 11 3;b5 13 1 2;b9 13 1 2"),
    ("convert", "n1 4 11 3;n10 2 2 7;n12 4 2 3;b4 10 11 3;b4 8 2 7;b2 10 2 3"),
    ("world", "c8 8 7;n4 3 4 4;n3 6 3 3;n9 6 4 4;n10 10 2 3;n7 2 3 2;w8 4 1 5;w8 8 3 1"),
    ("deck", "g3 1 11 9;w1 5 12 9;b3 7 5 1;d3 9 8 1;d3 11 6 1"),
    ("piano", "w1 3 14 11;k4 3 2 6;k8 3 2 6;k12 3 1 6;g3 10 1 4;g6 10 1 4;g9 10 1 4;g12 10 1 4;r1 2 14 1"),
    ("rewind", "p8 8 7;w8 8 5.4;k7 4 2 5;k7 8 4 2;y1 6 3 5;y3 7 3 3"),
    ("phone", "k4 0 9 16;l5 2 7 11;w7 14 3 1;y6 4 2 2;e5 9 7 4;n7 7 3 3"),
    ("maker", "l1 1 14 14;o1 12 14 3;n1 11 14 1;r3 6 4 2;y9 4 3 3;b10 8 3 3;k4 9 1 2"),
    ("visit", "o3 9 2.6;o1 5 2 3;o4 5 2 3;d8 9 2 1;d11 9 2 1;y13 5 3 9;r12 3 4 3;b14 9 1 3"),
    ("breathe", "c8 8 7;l8 8 5;w8 8 2.8"),
    ("puzzle", "b1 1 6 6;y8 1 7 6;n1 8 6 7;b5 3 3 2;y3 6 2 3;l3 3 1 1"),
    ("merge", "o1 1 6 6;y9 1 6 6;r1 9 6 6;p9 9 6 6;w3 3 2 2;w11 3 2 2;w3 11 2 2;w11 11 2 2"),
    ("bricks", "r1 1 4 2;y6 1 4 2;n11 1 4 2;y1 4 4 2;b6 4 4 2;r11 4 4 2;w8 9.5 1.5;c4 13 8 2"),
    ("mouse", "w8 5 4;w4 5 8 6;w8 11 4;g8 1 1 7;d7 3 2 3;g4 7 8 1"),
    ("bell", "y8 6 4;y4 6 8 5;o3 11 10 2;y7 1 2 2;o7 13 2 2"),
    ("dockside", "b1 2 14 12;l5 3 9 10;y2 4 2 2;r2 7 2 2;n2 10 2 2"),
    ("light", "y8 6.5 4.6;w8 6 2.4;g6 11 4 1;g6 13 4 1;d7 14 2 1"),
    ("paw", "o8 11 4;o3 6.5 1.9;o6 3.5 2;o10 3.5 2;o13 6.5 1.9"),
    ("me", "b1 1 14 14;s8 6 3.4;t5 2 6 2;k6 6 1 1;k9 6 1 1;r7 8 2 1;w3 11 10 4;w5 10 6 1"),
    ("looks", "r1 1 3 3;y5 1 3 3;n1 5 3 3;t12 4 2 3;t10 6 3 3;g8 8 3 2;c5 10 4 3;c3 12 5 2"),
];

type Pixels16 = [char; 256];

fn raster(ops: &str) -> Pixels16 {
    let mut p = ['.'; 256];
    for op in ops.split(';') {
        let ch = op.chars().next().unwrap_or('.');
        let n: Vec<f32> = op[1..].split(' ').filter_map(|v| v.parse().ok()).collect();
        for (i, q) in p.iter_mut().enumerate() {
            let (x, y) = ((i % 16) as f32, (i / 16) as f32);
            let on = match n[..] {
                [a, b, w, h] => x >= a && y >= b && x < a + w && y < b + h,
                [a, b, r] => (x + 0.5 - a).powi(2) + (y + 0.5 - b).powi(2) <= r * r,
                _ => false,
            };
            if on {
                *q = ch;
            }
        }
    }
    let solid = |i: i32, j: i32| (0..16).contains(&i) && (0..16).contains(&j) && p[(j * 16 + i) as usize] != '.';
    std::array::from_fn(|k| {
        let (i, j) = (k as i32 % 16, k as i32 / 16);
        if p[k] == '.' && (solid(i - 1, j) || solid(i + 1, j) || solid(i, j - 1) || solid(i, j + 1)) { 'k' } else { p[k] }
    })
}

fn pixels(name: &str) -> Option<&'static Pixels16> {
    static ALL: std::sync::OnceLock<Vec<(&str, Pixels16)>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| {
        let drawn = ART.iter().map(|(n, a)| {
            let mut p = ['.'; 256];
            a.trim_start_matches('\n').lines().enumerate().for_each(|(j, l)| l.chars().take(16).enumerate().for_each(|(i, ch)| p[j * 16 + i] = ch));
            (*n, p)
        });
        drawn.chain(SHAPES.iter().map(|(n, o)| (*n, raster(o)))).collect()
    });
    all.iter().find(|(n, _)| *n == name).map(|(_, p)| p)
}

/// Which picture a program has.
fn art_for(id: &str) -> Option<&'static str> {
    // (its own programs have the picture of those they stand for)
    let id = crate::natives::INSTEAD.iter().find(|(_, n)| *n == id).map_or(id, |(k, _)| *k);
    Some(match id {
        "Files" | "mb:files" | "dir" => "folder",
        "Editor" | "file" => "page",
        "Spreadsheet" => "table",
        "Web" => "globe",
        "mb:browser" => "browser",
        "mb:x" => "xwin",
        "Mail" => "mail",
        "Terminal" => "terminal",
        "Settings" => "settings",
        "Trash" => "trash",
        "Music" | "audio" => "music",
        "Video" | "video" => "video",
        "Pictures" | "mb:view" | "image" => "picture",
        "Paint" => "palette",
        "mb:monitor" => "gauge",
        "Help" => "help",
        "games" => "game",
        "Chat" => "chat",
        "Find" => "find",
        "Lock" => "lock",
        "Shutdown" => "power",
        "Feeds" => "feeds",
        "BBS" => "bbs",
        "BBSHost" => "server",
        "Messenger" => "bubbles",
        "YouTube" => "play",
        "TimeMachine" => "hourglass",
        "Network" => "netfolder",
        "Remote" => "remote",
        "Citrix" => "office",
        "Camera" => "camera",
        "Podcasts" => "mic",
        "Disc" => "disc",
        "Sound" => "speaker",
        "ASCIIArt" => "ascii",
        "Today" => "today",
        "Notes" => "note",
        "Dictionary" => "book",
        "Encyclopedia" => "globebook",
        "Calculator" => "calculator",
        "Agenda" | "Month" => "calendar",
        "Clock" => "clock",
        "Cardfile" => "cards",
        "Battery" => "battery",
        "Charmap" => "omega",
        "Print" => "printer",
        "USB" => "stick",
        "Backup" => "safe",
        "Fans" => "fan",
        "Typing" => "keyboard",
        "Sync" => "sync",
        "DOS" => "dos",
        "Wine" => "glass",
        "Store" => "shop",
        "Saver" => "moon",
        "Mines" => "bomb",
        "Solitaire" => "spade",
        "Reversi" => "stones",
        "Chess" => "pawn",
        "Sudoku" => "nine",
        "Stories" => "openbook",
        "MoonBuggy" => "buggy",
        "Snake" => "snake",
        "Robots" => "robot",
        "Hangman" => "gallows",
        "Adventure" => "compass",
        "Rain" => "cloud",
        "Worms" => "worm",
        "OpenX" => "xwindow",
        "Users" => "users",
        "Restart" => "again",
        "Install" => "install",
        "add" => "add",
        "mb:todo" => "todo",
        "mb:journal" => "journal",
        "mb:weather" => "weather",
        "mb:convert" => "convert",
        "mb:world" => "world",
        "mb:cards" => "deck",
        "mb:piano" => "piano",
        "mb:recorder" => "mic",
        "mb:breathe" => "breathe",
        "mb:rewind" => "rewind",
        "mb:visit" => "visit",
        "mb:phone" => "phone",
        "mb:maker" | "game-file" => "maker",
        "mb:puzzle" => "puzzle",
        "mb:merge" => "merge",
        "mb:bricks" => "bricks",
        "Settings:Pet" => "paw",
        "Settings:Face" => "me",
        "Settings:Mouse" => "mouse",
        "Settings:Notes" => "bell",
        "Settings:Clock" => "clock",
        "Settings:Night" => "moon",
        "Settings:Desk" => "xwindow",
        "Settings:Dock" => "dockside",
        "Settings:Keys" => "keyboard",
        "Settings:Light" => "light",
        "Settings:Reset" => "again",
        "mb:welcome" => "welcome",
        "mb:shop" => "shop",
        "mb:sticky" => "sticky",
        "mb:pairs" => "pairs",
        "mb:four" => "four",
        "Settings:Wi-Fi" => "wifi",
        "Settings:Hotspot" => "hotspot",
        "Settings:Bluetooth" => "bluetooth",
        "Settings:Network" => "netstate",
        "Settings:Update" => "fresh",
        "Settings:Looks" => "looks",
        "Settings:Wallpaper" => "photo",
        "Settings:Screen" => "bigger",
        "Settings:Saver" => "moon",
        "Settings:Sound" => "speaker",
        "Settings:Tiles" => "today",
        "Settings:Access" => "access",
        "Settings:Printers" => "printer",
        "Settings:Email" => "mail",
        "Settings:Remote" => "remote",
        "Settings:Users" => "users",
        "Settings:Password" => "key",
        "Settings:Login" => "door",
        "Settings:Parental" => "family",
        "Settings:Keyboard" | "Keyboard" => "keyboard",
        "Settings:Date" => "calendar",
        "Settings:Battery" => "battery",
        "Settings:Swap" | "Settings:Tasks" => "gauge",
        "Settings:Software" => "shop",
        "Settings:About" => "info",
        "mb:about" => "info",
        "mb:looks" => "looks",
        _ => return None,
    })
}

/// The drawn ones of the modern style, where shapes of whole pixels are not enough.
const FLAT: &[(&str, &str)] = &[
    ("folder", "<path d='M1 2.5h5.2l1.6 1.8H15v2H1z' fill='#d99a1e'/><path d='M1 5.6h14v8.4H1z' fill='#ffcb4f'/><path d='M1 13h14v1H1z' fill='#eab038'/>"),
    ("page", "<path d='M3 .8h7l3 3v11.4H3z' fill='#fff'/><path d='M10 .8v3h3z' fill='#b9c2cf'/><path d='M5 6.4h6M5 8.4h6M5 10.4h6M5 12.4h4' stroke='#3f7fc4' stroke-width='.9'/>"),
    ("table", "<path d='M1.5 1.5h13v13h-13z' fill='#1f8a53'/><path d='M3 5h10v8H3z' fill='#fff'/><path d='M3 7.6h10M3 10.3h10M6.3 5v8M9.7 5v8' stroke='#1f8a53' stroke-width='.8'/><path d='M3 2.8h6v1H3z' fill='#bfe5cf'/>"),
    ("globe", "<circle cx='8' cy='8' r='7' fill='#2f86d6'/><path d='M8 1c-5 4-5 10 0 14M8 1c5 4 5 10 0 14M1.4 6h13.2M1.4 10h13.2M8 1v14' fill='none' stroke='#d9ecfb' stroke-width='.8'/>"),
    ("browser", "<circle cx='8' cy='8' r='7' fill='#2f86d6'/><path d='M8 1c-5 4-5 10 0 14M8 1c5 4 5 10 0 14M1.4 6h13.2M1.4 10h13.2' fill='none' stroke='#d9ecfb' stroke-width='.8'/><path d='M7.5 7.5l7.5 3-3.2 1.2-1.2 3.3z' fill='#fff' stroke='#1d4f86' stroke-width='.6'/>"),
    ("mail", "<path d='M1 3h14v10.5H1z' fill='#3f8ad8'/><path d='M1 3l7 6 7-6z' fill='#dcebfa'/><path d='M1 13.5l5-5.6M15 13.5l-5-5.6' stroke='#2b69ab' stroke-width='.7'/>"),
    ("terminal", "<path d='M1 2h14v12H1z' fill='#24282f'/><path d='M1 2h14v1.8H1z' fill='#7d8694'/><path d='M3.2 6l2.6 2.2-2.6 2.2M7.4 11h4' fill='none' stroke='#fff' stroke-width='1.1'/>"),
    ("settings", "<path d='M6.9 1h2.2l.4 1.9 1.3.5 1.6-1 1.6 1.6-1 1.6.5 1.3 1.9.4v2.2l-1.9.4-.5 1.3 1 1.6-1.6 1.6-1.6-1-1.3.5-.4 1.9H6.9l-.4-1.9-1.3-.5-1.6 1L2 12.8l1-1.6-.5-1.3L.6 9.5V7.3l1.9-.4.5-1.3-1-1.6 1.6-1.6 1.6 1 1.3-.5z' fill='#6b7686'/><circle cx='8' cy='8.3' r='2.6' fill='#eef1f5'/>"),
    ("trash", "<path d='M3.4 4.5h9.2l-.8 10.5H4.2z' fill='#8f9aab'/><path d='M2.4 2.8h11.2v1.7H2.4zM6 1.4h4v1.4H6z' fill='#69758a'/><path d='M6.2 6.5l.3 6.5M8 6.5V13M9.8 6.5L9.5 13' stroke='#e4e9f0' stroke-width='.8'/>"),
    ("music", "<path d='M1 1h14v14H1z' fill='#d0407c'/><path d='M6.2 4.2l5.6-1.2v7.2' fill='none' stroke='#fff' stroke-width='1.2'/><path d='M6.2 4v7.4' stroke='#fff' stroke-width='1.2'/><ellipse cx='5' cy='11.6' rx='1.8' ry='1.4' fill='#fff'/><ellipse cx='10.6' cy='10.4' rx='1.8' ry='1.4' fill='#fff'/>"),
    ("video", "<path d='M1 2.5h14v11H1z' fill='#3d4350'/><path d='M1 2.5h2.2v11H1zM12.8 2.5H15v11h-2.2z' fill='#2a2f39'/><path d='M1.6 4h1v1.2h-1zM1.6 7.4h1v1.2h-1zM1.6 10.8h1V12h-1zM13.4 4h1v1.2h-1zM13.4 7.4h1v1.2h-1zM13.4 10.8h1V12h-1z' fill='#cfd6e0'/><path d='M6.4 5.2l4.4 2.8-4.4 2.8z' fill='#fff'/>"),
    ("picture", "<path d='M1 2.5h14v11H1z' fill='#fff'/><path d='M2 3.5h12v9H2z' fill='#8fcbf2'/><circle cx='5' cy='6' r='1.3' fill='#ffd65c'/><path d='M2 12.5l4-4.5 2.6 2.8 2.4-2.6 3 3.4v.9z' fill='#2f8f5b'/>"),
    ("palette", "<path d='M8 1.4C4 1.4 1 4.2 1 7.9s2.9 6.7 6.4 6.7c1.6 0 1.4-1.4 1-2.2-.5-1.2.3-2 1.5-2h2.2c1.7 0 2.9-1.1 2.9-2.7C15 4 12 1.4 8 1.4z' fill='#e9c79a'/><circle cx='4.3' cy='6.4' r='1.2' fill='#d9424e'/><circle cx='7.2' cy='4.2' r='1.2' fill='#f0b429'/><circle cx='10.7' cy='4.7' r='1.2' fill='#3a9b5c'/><circle cx='4.5' cy='9.9' r='1.2' fill='#3578c9'/>"),
    ("gauge", "<path d='M1 2.5h14v11H1z' fill='#f7f9fb'/><path d='M1 2.5h14v11H1z' fill='none' stroke='#2b7fc7' stroke-width='1'/><path d='M1.5 9.5h2.6l1.7-4.2 2.5 6.4 1.9-4 .9 1.8h3.4' fill='none' stroke='#2b7fc7' stroke-width='1.1'/>"),
    ("help", "<circle cx='8' cy='8' r='7' fill='#2b7fc7'/><path d='M5.8 6.2c0-1.4 1-2.3 2.3-2.3s2.3.8 2.3 2c0 1.7-2.3 1.7-2.3 3.5' fill='none' stroke='#fff' stroke-width='1.4'/><circle cx='8.1' cy='11.7' r='.95' fill='#fff'/>"),
    ("game", "<path d='M4.2 4h7.6c2 0 3.2 2.5 3.2 5.5 0 3-2.4 3.4-3.6 1.4l-.4-.7H5l-.4.7C3.4 12.9 1 12.5 1 9.5 1 6.5 2.2 4 4.2 4z' fill='#5a6577'/><path d='M3.8 7.3h3M5.3 5.8v3' stroke='#fff' stroke-width='1'/><circle cx='10.3' cy='8.2' r='.9' fill='#f0b429'/><circle cx='12' cy='6.5' r='.9' fill='#e25563'/>"),
    ("chat", "<path d='M1 2.5h14v9H7.5L4 14.7v-3.2H1z' fill='#2f9e78'/><path d='M3.5 5.5h9M3.5 8.3h6' stroke='#fff' stroke-width='1'/>"),
    ("find", "<circle cx='6.5' cy='6.5' r='4.4' fill='#dcecfb' stroke='#4b5768' stroke-width='1.5'/><path d='M9.9 9.9l4.3 4.3' stroke='#4b5768' stroke-width='2'/>"),
    ("lock", "<path d='M4.8 7.5V5a3.2 3.2 0 016.4 0v2.5' fill='none' stroke='#6b7686' stroke-width='1.5'/><path d='M3 7h10v7.5H3z' fill='#e5a823'/><path d='M7.3 9.5h1.4v2.8H7.3z' fill='#5e430a'/>"),
    ("power", "<circle cx='8' cy='8' r='7' fill='#c9343f'/><path d='M5.4 5.2a3.9 3.9 0 105.2 0M8 3.2v4.6' fill='none' stroke='#fff' stroke-width='1.3'/>"),
    ("wifi", "<circle cx='8' cy='8' r='7' fill='#2b7fc7'/><path d='M3.6 7.2a6.2 6.2 0 018.8 0M5.2 9a4 4 0 015.6 0' fill='none' stroke='#fff' stroke-width='1.2'/><circle cx='8' cy='11.3' r='1.2' fill='#fff'/>"),
    ("clock", "<circle cx='8' cy='8' r='7' fill='#3b4555'/><circle cx='8' cy='8' r='5.7' fill='#f7f9fb'/><path d='M8 4.2V8l2.7 1.7' fill='none' stroke='#3b4555' stroke-width='1.2'/>"),
    ("info", "<circle cx='8' cy='8' r='7' fill='#2b7fc7'/><circle cx='8' cy='4.6' r='1' fill='#fff'/><path d='M8 6.8v5' stroke='#fff' stroke-width='1.6'/>"),
    ("calendar", "<path d='M1.5 2.5h13V14.5h-13z' fill='#fff'/><path d='M1.5 2.5h13v3.2h-13z' fill='#c9343f'/><path d='M4.3 1v2.8M11.7 1v2.8' stroke='#5e6877' stroke-width='1.2'/><path d='M4 8h1.6M7.2 8h1.6M10.4 8H12M4 10.3h1.6M7.2 10.3h1.6M10.4 10.3H12M4 12.5h1.6M7.2 12.5h1.6' stroke='#5e6877' stroke-width='1.3'/>"),
    ("shop", "<path d='M2 5.2h12l-.8 9.6H2.8z' fill='#2b7fc7'/><path d='M5.4 7V4a2.6 2.6 0 015.2 0v3' fill='none' stroke='#1c568a' stroke-width='1.1'/><path d='M8 7.7v4.2M6.1 10.2L8 12.1l1.9-1.9' fill='none' stroke='#fff' stroke-width='1.2'/>"),
    ("users", "<circle cx='11' cy='5.5' r='2.3' fill='#8fa3bd'/><path d='M7.5 13.5c0-3 1.3-4.6 3.5-4.6s4 1.6 4 4.6z' fill='#8fa3bd'/><circle cx='5.5' cy='5' r='2.8' fill='#2b7fc7'/><path d='M1 14c0-3.6 1.7-5.4 4.5-5.4S10 10.4 10 14z' fill='#2b7fc7'/>"),
    ("me", "<circle cx='8' cy='8' r='7.2' fill='#8fa3bd'/><circle cx='8' cy='6' r='2.7' fill='#fff'/><path d='M3 13.2c.6-2.7 2.3-4 5-4s4.4 1.3 5 4a7.2 7.2 0 01-10 0z' fill='#fff'/>"),
    ("keyboard", "<path d='M1 4h14v8.5H1z' fill='#5e6877'/><path d='M2.5 6h1.3M5 6h1.3M7.4 6h1.3M9.8 6h1.3M12.2 6h1.3M2.5 8.2h1.3M5 8.2h1.3M7.4 8.2h1.3M9.8 8.2h1.3M12.2 8.2h1.3M4.5 10.6h7' stroke='#fff' stroke-width='1.2'/>"),
    ("speaker", "<path d='M1.5 5.7h3L8.3 2.3v11.4L4.5 10.3h-3z' fill='#4b5768'/><path d='M10.2 5.6a3.6 3.6 0 010 4.8M12 3.7a6.2 6.2 0 010 8.6' fill='none' stroke='#2b7fc7' stroke-width='1.2'/>"),
    ("calculator", "<path d='M2.5 1h11v14h-11z' fill='#4b5768'/><path d='M4 2.5h8v3H4z' fill='#d3ecd9'/><path d='M4 7h2v2H4zM7 7h2v2H7zM4 10h2v2H4zM7 10h2v2H7zM4 13h5v1H4z' fill='#eef1f5'/><path d='M10 7h2v2h-2zM10 10h2v4h-2z' fill='#e5a823'/>"),
    ("note", "<path d='M2 1.5h12v13H2z' fill='#ffd95c'/><path d='M2 1.5h12v2.2H2z' fill='#e5b022'/><path d='M4 6.5h8M4 8.8h8M4 11.1h5' stroke='#7a5c0c' stroke-width='.9'/>"),
    ("weather", "<circle cx='10.7' cy='5.2' r='3.4' fill='#ffc233'/><path d='M4.3 13a3 3 0 01-.3-6 4 4 0 017.5 1h.6a2.5 2.5 0 010 5z' fill='#a9bdd4'/><path d='M4.3 12.2a2.2 2.2 0 01-.1-4.4 3.4 3.4 0 016.5.9h1.4a1.75 1.75 0 010 3.5z' fill='#eef4fa'/>"),
    ("welcome", "<circle cx='8' cy='8' r='7' fill='#2f9e78'/><path d='M4.6 8.2l2.5 2.5 4.5-5' fill='none' stroke='#fff' stroke-width='1.5'/>"),
    ("again", "<path d='M12.9 5.3A5.7 5.7 0 1013.7 8' fill='none' stroke='#2f9e78' stroke-width='1.7'/><path d='M14.3 2v4.5H9.8z' fill='#2f9e78'/>"),
    ("fresh", "<circle cx='8' cy='8' r='7' fill='#2b7fc7'/><path d='M8 3.5v6.3M5.3 7.3L8 10l2.7-2.7M4.8 12.2h6.4' fill='none' stroke='#fff' stroke-width='1.3'/>"),
    ("door", "<path d='M3 1h8v14H3z' fill='#8a5a34'/><path d='M4.3 2.3h5.4v11.4H4.3z' fill='#b98050'/><circle cx='8.7' cy='8.3' r='.7' fill='#ffe08a'/><path d='M10.5 6.5l3 1.9-3 1.9' fill='none' stroke='#2b7fc7' stroke-width='1.3'/>"),
];

/// A picture without an outline of its own gets a faint one, to be seen on
/// every ground.
fn rimmed(i: Img) -> Img {
    let (w, h) = (i.w, i.h);
    let at = |x: i32, y: i32| if (0..w).contains(&x) && (0..h).contains(&y) { i.px[(y * w + x) as usize] >> 24 } else { 0 };
    let mut out = i.clone();
    for y in 0..h {
        for x in 0..w {
            let near = at(x - 1, y).max(at(x + 1, y)).max(at(x, y - 1)).max(at(x, y + 1));
            let k = (y * w + x) as usize;
            if near > at(x, y) {
                out.px[k] = over(near * 60 / 255 << 24, out.px[k]);
            }
        }
    }
    out
}

/// The shapes of an icon without outline and with smooth edges.
fn shapes(ops: &str, n: i32) -> Img {
    let mut out = Img::new(n, n);
    let k = n as f32 / 16.0;
    for op in ops.split(';') {
        let col = PALETTE.iter().find(|p| op.starts_with(p.0)).map(|p| p.1);
        let v: Vec<f32> = op[1..].split(' ').filter_map(|v| v.parse::<f32>().ok()).map(|v| v * k).collect();
        let line = match v[..] {
            [x, y, w, h] => vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
            [x, y, r] => oval(x, y, r, r),
            _ => continue,
        };
        for (p, a) in out.px.iter_mut().zip(coverage(&[line], n, n, false)).filter(|(_, a)| *a > 0) {
            *p = match col {
                Some(c) => over(*p, (a as u32) << 24 | c),
                None => ((*p >> 24) * (255 - a as u32) / 255) << 24 | (*p & 0xffffff),
            };
        }
    }
    out
}

/// The modern picture `name`, `n` pixels a side.
fn flat(name: &str, n: i32) -> Option<Rc<Img>> {
    thread_local!(static ALL: RefCell<HashMap<(String, i32), Rc<Img>>> = RefCell::new(HashMap::new()));
    let key = (name.to_string(), n);
    if let Some(i) = ALL.with(|a| a.borrow().get(&key).cloned()) {
        return Some(i);
    }
    let i = match FLAT.iter().find(|f| f.0 == name) {
        Some((_, s)) => svg(&format!("<svg viewBox='0 0 16 16'>{}</svg>", s), n)?,
        None => shapes(SHAPES.iter().find(|s| s.0 == name)?.1, n),
    };
    let i = Rc::new(rimmed(i));
    ALL.with(|a| a.borrow_mut().insert(key, i.clone()));
    Some(i)
}

/// The same in any size, for the modern style.
pub fn sized(c: &mut Canvas, x: i32, y: i32, n: i32, id: &str, sign: &str, cat: &str) {
    if let Some(i) = crate::appicon::of(id, n) {
        return i.draw(c, x, y);
    }
    if let Some(i) = art_for(id).and_then(|a| flat(a, n)) {
        return i.draw(c, x, y);
    }
    // A tile with the two letters it has.
    let bg = mix(category_colour(cat), 0x40506a, 90);
    c.fill(Rect::new(x, y, n, n), bg);
    let t: String = sign.chars().filter(|c| !c.is_whitespace()).take(2).collect();
    c.text_center(Rect::new(x, y, n, n), &t, 0xffffff);
}

/// Draw the program's icon with pixels `n` times as large (16n x 16n).
pub fn draw(c: &mut Canvas, x: i32, y: i32, n: i32, id: &str, sign: &str, cat: &str) {
    if modern() {
        return sized(c, x, y, 16 * n, id, sign, cat);
    }
    if let Some(i) = crate::appicon::of(id, 16 * n) {
        return i.draw(c, x, y);
    }
    if let Some(art) = art_for(id).and_then(pixels) {
        for (i, ch) in art.iter().enumerate() {
            if let Some((_, p)) = PALETTE.iter().find(|p| p.0 == *ch) {
                c.fill(Rect::new(x + i as i32 % 16 * n, y + i as i32 / 16 * n, n, n), *p);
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
        Some("kbgame") => "game-file",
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
    fn every_program_has_a_picture() {
        for (n, ops) in SHAPES {
            assert!(ops.split(';').all(|o| (o.starts_with('.') || PALETTE.iter().any(|p| o.starts_with(p.0))) && matches!(o[1..].split(' ').filter(|v| v.parse::<f32>().is_ok()).count(), 3 | 4)), "{}", n);
            assert!(flat(n, 24).is_some(), "{}", n);
            let p = pixels(n).unwrap();
            assert!(p.iter().filter(|c| **c != '.').count() > 60, "{}", n);
        }
        for l in crate::natives::TABLE.lines() {
            let id = l.split('|').next().unwrap();
            assert!(art_for(id).and_then(pixels).is_some(), "{}", id);
        }
    }

    #[test]
    fn the_flat_ones_can_be_drawn() {
        for (n, _) in FLAT {
            for size in [16, 32, 48] {
                let i = flat(n, size).unwrap_or_else(|| panic!("{}", n));
                assert!(i.px.iter().filter(|p| **p >> 24 > 200).count() as i32 > size * size / 10, "{} {}", n, size);
            }
            assert!(pixels(n).is_some(), "{}", n);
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
