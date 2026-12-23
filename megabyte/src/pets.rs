//! Animals that live on the desktop: they walk about, sleep, play, want to be
//! stroked, and know a thing or two. And their page in Settings.
use crate::edit::Field;
use crate::games::Dice;
use crate::gfx::{mix, text_width, wrap, Canvas, Color, Rect};
use crate::keys::{Key, Sym};
use crate::look::{Look, Settings};
use crate::natives::{button, scroll_mark, Ask, Mouse, Native};
use crate::sys;
use std::path::Path;
use std::time::{Duration, Instant};

// --- how they look: 16 x 12 pixels, going to the right ------------------------------------------
/// '#' the outline, o s w the coat (its colour, the dark one, the light one),
/// e the eye, p the nose, y a beak and feet.
struct Art {
    body: [&'static str; 10],
    /// Standing, and the two steps of walking.
    legs: [[&'static str; 2]; 3],
}

const CAT: Art = Art {
    body: [
        "................", "#.........#...#.", "#o#......#o#.#o#", ".#o#.....#ooooo#", ".#o#....#oeoooeo", "..#o####ooooopoo", "..#ososososowww#", "..#ooooooooo###.", "..#owwwwwwoo#...", "..#oo####oo#....",
    ],
    legs: [["..#o#....#o#....", "..##.....##....."], [".#o#.#o##o#.....", ".##..##.##......"], ["...#o#...#o#....", "...##....##....."]],
};
const DOG: Art = Art {
    body: [
        "................", "#........####...", "##......#ossso#.", ".#o#....#soeoo##", "..#o####ssooooo#", "..#ooooosoowww#.", "..#oooooooo###..", "..#owwwwwoo#....", "..#oooooooo#....", "..#oo####oo#....",
    ],
    legs: [["..#o#....#o#....", "..##.....##....."], [".#o#....#o#.....", ".##.....##......"], ["...#o#....#o#...", "...##.....##...."]],
};
const PENGUIN: Art = Art {
    body: [
        "................", ".....#####......", "....#ooooo#.....", "....#owewe#.....", "....#owyyy#.....", "...#oowwwoo#....", "..#oowwwwwoo#...", "..#oowwwwwoo#...", "..#o#wwwww#o#...", "...##wwwww##....",
    ],
    legs: [["....#######.....", "....yyy.yyy....."], ["....#######.....", "...yyy..yyy....."], ["....#######.....", ".....yyy..yyy..."]],
};
const RABBIT: Art = Art {
    body: [
        ".........##.##..", "........#o##o#..", "........#p##p#..", "........#oooo##.", "........#ooeooo#", "..######ooooopp#", ".#oooooooowww##.", "wwooooooooww#...", "ww#osoooooo#....", "..#osssoooo#....",
    ],
    legs: [["..#ooo###oo#....", "...####..###...."], ["..#oo#..#oo#....", ".####....###...."], ["...#ooo#oo#.....", "....###.###....."]],
};
const FOX: Art = Art {
    body: [
        "..........#...#.", ".........#o#.#o#", ".........#ooooo#", "###.....#oeoooeo", "#ww#####ooooowww", "#woooooosooowww#", ".#oooooooooo###.", "..##ooowwwoo#...", "....#oo###oo#...", "....#s#..#s#....",
    ],
    legs: [["....#s#..#s#....", "....##...##....."], ["...#s#....#s#...", "...##.....##...."], [".....#s##s#.....", ".....##.##......"]],
};
const DUCK: Art = Art {
    body: [
        "................", ".........####...", "........#oooo#..", "........#ooeoyy.", "........#oooyyyy", ".##.....#ooo#...", "#oo######ooo#...", "#ooosssooooo#...", ".#oossssoooo#...", "..##ooooooo#....",
    ],
    legs: [["....#######.....", "......yy.yy....."], ["....#######.....", ".....yy...yy...."], ["....#######.....", ".......yyyy....."]],
};
const HEDGEHOG: Art = Art {
    body: [
        "................", "................", "................", "....s.s.s.s.....", "..s#s#s#s#s#s...", ".s#sssssssss#...", ".#ssosssossss##.", "s#sssssssssoooo#", ".#sosssossoeooo.", ".#ssssssooooooo#",
    ],
    legs: [["..#ooooooooo##..", "...##.##.##....."], ["..#ooooooooo##..", "..##..##..##...."], ["..#ooooooooo##..", "....##.##.##...."]],
};
const TURTLE: Art = Art {
    body: [
        "................", "................", "................", "....######......", "...#sosossos#...", "..#soosoosoo#...", ".#soosoosoos###.", ".#ssssssssss#ww#", "..##########wwew", ".#wwwwwwwwwwwww#",
    ],
    legs: [["..#ww#....#ww#..", "..####....####.."], [".#ww#......#ww#.", ".####......####."], ["...#ww#..#ww#...", "...####..####..."]],
};

/// A coat: the name and its three colours.
type Coat = (&'static str, [Color; 3]);
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    art: &'static Art,
    pub coats: &'static [Coat],
    /// What it likes to eat, how it sounds: a word and two tones.
    treat: &'static str,
    sound: (&'static str, f32, f32),
    names: &'static [&'static str],
    /// Steps a second, more or less.
    quick: f32,
    says: &'static [&'static str],
    stroked: &'static [&'static str],
    fed: &'static [&'static str],
    plays: &'static [&'static str],
}

pub const KINDS: &[Kind] = &[
    Kind {
        id: "cat", name: "Cat", art: &CAT, treat: "a little fish", sound: ("Meow!", 700.0, 520.0), quick: 1.0,
        coats: &[("Ginger", [0xf0a04b, 0xc9702f, 0xfff3dc]), ("Black and white", [0x3a3644, 0x24202c, 0xffffff]), ("Grey", [0x9aa0b0, 0x6f7588, 0xe8ecf4]), ("White", [0xf4f0ea, 0xd4cdc4, 0xffffff]), ("Cream", [0xf0e0c8, 0x8a6a52, 0xfff8ec])],
        names: &["Mochi", "Luna", "Tiger", "Minka", "Pixel", "Frieda"],
        says: &[
            "I opened a window once. Now I sit in it.", "The mouse here does not taste of anything. I checked.", "Save now and then. Ctrl+S! I would, if I had thumbs.", "I am not sleeping. I am looking at the inside of my eyelids.", "Is that box empty? It is mine now.",
            "Looks has a night flight over a city as a screen saver. No mice there, though.", "I walked over the keyboard. You are welcome.", "Alt+Tab goes from window to window. I go from lap to lap.", "Curiosity did not kill anybody. It found the settings.", "I pushed a file off the desktop. It was in my way.",
            "The four little squares near the clock are four desktops. I sleep on all of them.", "Five more minutes. Or hours.", "I knocked, but nobody opened the door. Then I did not want to go in.", "Dogs come when they are called. I take a message.", "That cursor moves very suspiciously.",
            "If I fits, I sits. That is not grammar, that is a rule.", "Sunbeam at the lower left. I was here first.", "My to-do list: nap, nap, supervise, nap.", "You may continue working. I allow it.", "I dreamed of tuna. The folder Pictures has none.",
            "Everything on this screen belongs to me. You may use it.", "Red dot? Where? WHERE?", "I have nine lives and one backup. You?", "The Journal has a face for today. Mine is always the smug one.",
        ],
        stroked: &["Purrrrr.", "A little to the left. Yes. There.", "Behind the ear, please.", "Do not stop.", "You may do that for exactly nine more seconds.", "Prrrr… you will do.", "That is enough. No, wait. Go on.", "My engine is running."],
        fed: &["Fish! You remembered!", "Is there a second one?", "Acceptable.", "I shall not scratch the wallpaper today."],
        plays: &["Got it! Did you see that?", "It was the ball's fault.", "Now I need a nap.", "I let it win."],
    },
    Kind {
        id: "dog", name: "Dog", art: &DOG, treat: "a biscuit", sound: ("Woof!", 320.0, 240.0), quick: 1.35,
        coats: &[("Brown", [0xb8763c, 0x7a4a24, 0xf4e0c0]), ("Golden", [0xe8b860, 0xb88838, 0xfff0d0]), ("Black", [0x3c3a46, 0x26242e, 0xb8785a]), ("White with spots", [0xf4f0ea, 0x4a4450, 0xffffff])],
        names: &["Bello", "Rex", "Bruno", "Lucky", "Daisy", "Waldi"],
        says: &[
            "You are back! You were gone for a whole minute!", "Is it walk time? Is it now? Now?", "I guarded the desktop. Nobody took anything.", "Who is a good computer? You are!", "I found a stick. It says USB on it.", "You type so well. I am proud of you.",
            "I buried a file. Ctrl+Space sniffs it out again.", "The postman came. It was only an email. I barked anyway.", "Best day ever! Same as yesterday!", "I chased my tail. It was behind me the whole time.", "Take a break! Breaks are walks. Walks are the best.",
            "I like all of your windows. This one most. And that one.", "If you throw something away I can bring it back. So can the trash.", "A squirrel! No. An icon. Sorry.", "I know sit, stay, and Ctrl+S.", "You smell of cookies. Did the browser give you some?",
            "Let me help! What are we doing?", "My friend the cat says hello. She did not, but she meant it.", "Weather says sun. That means: ball!", "Did you drink some water today? I did. From the big bowl.", "I am a very good listener. Biscuit? I heard biscuit.",
            "Everything is better together. Even spreadsheets.", "I will wait here. I am good at waiting. Are you done?", "I dug a hole in the wallpaper. Just kidding!",
        ],
        stroked: &["More! More! More!", "Oh yes. Belly too?", "My leg does that by itself!", "You are my favourite. Everybody is. But you more.", "Wag wag wag wag.", "I love this. I love you. I love that chair.", "Again?", "This is the best hand in the world."],
        fed: &["BISCUIT!", "For me? All of it?", "Gone. What biscuit? Is there another?", "Best. Snack. Ever. Again."],
        plays: &["Throw it! Throw it! Throw it!", "I have it! You want it? You cannot have it. Here.", "That was the best ball of my life.", "Once more! And then once more!"],
    },
    Kind {
        id: "penguin", name: "Penguin", art: &PENGUIN, treat: "a sardine", sound: ("Honk!", 210.0, 260.0), quick: 0.7,
        coats: &[("Black and white", [0x2a2e44, 0x1a1c2c, 0xffffff]), ("Blue", [0x3f6fb0, 0x2a4c80, 0xf4f8ff]), ("Grey, still small", [0x9aa4b4, 0x707a8c, 0xf0f2f6]), ("Pink", [0xd8789a, 0xa85272, 0xfff0f4])],
        names: &["Pip", "Frost", "Waddle", "Pablo", "Snow", "Olga"],
        says: &[
            "I am always dressed for the occasion.", "I would run, but then I would fall. So I waddle.", "Your computer is nicely cool. Well done.", "Do you know who invented sliding? We did.", "This whole system has something of a penguin in it.", "I tried to fly. Then I tried the screen saver. That flies.",
            "Look at Northern lights, the wallpaper. That is my street.", "Frost is a fine look. I am not biased.", "In a storm we stand close together. Try it with your backups.", "An iceberg shows a tenth of itself. Right-click shows the rest.", "I counted the fish in Under water. Fifteen. I want them all.",
            "Slow and steady gets there as well. With style.", "One egg, one job. Do one thing at a time.", "It is warm in here. Is something busy? System Monitor knows.", "My bow tie? I was born with it.", "South is down. On this screen, too.", "Huddle up! That means: save your work.",
            "I once walked seventy miles for dinner. You click.", "Brrr. Lovely.", "Weather says snow? Pack nothing. Go!", "I have no knees. That is not true, but people say so.", "A penguin in a library whispers: honk.", "If it slides, it glides.", "Nobody has ever been sad while watching me walk.",
        ],
        stroked: &["Honk honk.", "Careful with the suit.", "Warm hands. Unusual. Nice.", "I shall lean on you a little.", "Flap flap flap!", "You may join the colony.", "My feet are doing the happy dance.", "Hm. Yes. Very good."],
        fed: &["Sardine! Straight down.", "Glup.", "Fresh! You have taste.", "Another one, for the egg."],
        plays: &["Wheeee!", "I slid. On purpose.", "Snowball next time?", "Ten points for style."],
    },
    Kind {
        id: "rabbit", name: "Rabbit", art: &RABBIT, treat: "a carrot", sound: ("Thump!", 180.0, 150.0), quick: 1.5,
        coats: &[("White", [0xf6f2ee, 0xd8ccc4, 0xffffff]), ("Brown", [0xa87a54, 0x7c5638, 0xf4e6d4]), ("Grey", [0x9a9eae, 0x74788a, 0xf2f2f6]), ("Black", [0x3c3846, 0x282430, 0xc8c2d0])],
        names: &["Hops", "Clover", "Flocke", "Pepper", "Button", "Emma"],
        says: &[
            "Hop, hop. That is how I scroll.", "I am all ears. Literally.", "Did you hear that? I did. I hear everything.", "I multiplied two numbers. They became forty.", "Carrots are good for the eyes. So is Night light.", "I dug a tunnel. It is one of the screen savers now.",
            "Quick! Super and an arrow puts a window aside.", "Never put all your files on one stick.", "I am late! No. The clock says I am not.", "Soft is strong.", "There is a meadow among the wallpapers. I tasted the flowers.", "My nose does that by itself.",
            "If something frightens you, hop away first and think then. Good for strange emails, too.", "I can turn my ears to two windows at once.", "Lettuce begin. That is a joke. A leafy one.", "Small steps. Big hops. Both count.", "I put a carrot into the To Do list. Twice.", "Shhh. The hedgehog sleeps.",
            "One, two, many. That is how rabbits count.", "A hat? No, thank you. Bad memories.", "I like the space between the windows. It is cosy.", "Spring is a feeling. You can have it in December.", "Twitch, twitch. All clear.", "Drink some water and stretch your ears. Your arms, I mean.",
        ],
        stroked: &["So soft, I know.", "Between the ears. Yes.", "I flop over now. That is a compliment.", "My heart goes very fast. It always does.", "Gentle. Thank you.", "Chatter, chatter. That is my purring.", "Again, from nose to tail.", "You have quiet hands."],
        fed: &["Crunch crunch crunch.", "Orange! My favourite flavour.", "The green end, too, please.", "I shall hide half of it. Do not look."],
        plays: &["Zoom!", "I jumped over it. Twice.", "Binky! That is what we call this.", "Catch me! You cannot."],
    },
    Kind {
        id: "fox", name: "Fox", art: &FOX, treat: "some berries", sound: ("Yip!", 620.0, 820.0), quick: 1.25,
        coats: &[("Red", [0xe8702c, 0x4a2c24, 0xffffff]), ("Arctic", [0xf0f4f8, 0xb8c4d0, 0xffffff]), ("Silver", [0x70788a, 0x343846, 0xe4e8f0]), ("Sand", [0xe0b478, 0xa87c4a, 0xfff4e0])],
        names: &["Reineke", "Ember", "Rusty", "Saffron", "Finn", "Ruby"],
        says: &[
            "Psst. Right-click. That is where the clever things are.", "I know a shortcut. I know all of them: look in Help.", "The grapes were not sour. I simply had the wrong password.", "Trust, but look at the address first.", "Quick brown fox, at your service. The lazy dog is over there.",
            "Somebody asks for your password in an email? Ha. Amateurs.", "I went through the trash. Very interesting.", "Good things hide in More settings. I have hidden there myself.", "I never take the straight way. It is boring.", "The moon is out. Time for the best ideas.", "What does the fox say? It says: make a backup.",
            "I sorted your icons. In my head. They looked wonderful.", "I heard the ducks have a secret. I will find out.", "A clever plan needs a sticky note.", "Four words make a better password than one odd one.", "I was never here.", "My tail is my blanket. What is your excuse?", "Shh. Listen. Nothing. Beautiful.",
            "Type what you want into Programs. It understands more than it looks.", "Chess? I open with the fox gambit.", "Orange is not a colour. It is an attitude.", "I am not up to anything. Why do you ask?", "The forest wallpaper has a door. Keep looking.", "Two windows, side by side: drag one to each edge. You are welcome.",
        ],
        stroked: &["You found the good spot. Clever.", "Mind the tail. It is precious.", "I allow this. Tell nobody.", "Heh. That tickles.", "Hmm. We could be friends.", "Yip.", "My fur is winter quality, you know.", "I trust you a little more now."],
        fed: &["Berries! How did you know?", "I would have found them anyway.", "One for now, one for the hiding place.", "You are cleverer than you look."],
        plays: &["Too slow!", "I was behind you all the time.", "A feint! And a jump!", "I hid the ball. Good luck."],
    },
    Kind {
        id: "duck", name: "Duck", art: &DUCK, treat: "some peas", sound: ("Quack!", 460.0, 380.0), quick: 0.9,
        coats: &[("Yellow", [0xf5cf42, 0xd8a628, 0xfff4c0]), ("White", [0xf8f8f4, 0xd0d4d8, 0xffffff]), ("Brown", [0xa88058, 0x7a5a3c, 0xe8d4b8]), ("Blue", [0x6aa8e0, 0x4680b8, 0xe8f4ff])],
        names: &["Quax", "Daphne", "Puddle", "Erna", "Sir Quack", "Lotte"],
        says: &[
            "Quack.", "Tell me your problem, slowly, from the beginning. … There, you see? You found it yourself.", "Calm on top, paddling below. Like you.", "Water off my back. Try it with rude emails.", "I looked at Under water. Much too wet.", "Rain! At last! Look at Weather.", "Get your ducks in a row: a folder for each.",
            "I float, therefore I am.", "Is there a pond in Settings? There ought to be.", "Bread is bad for ducks. Cookies are bad for browsers. Think about it.", "I put everything on one bill. That is a joke about money.", "Follow me! I do not know where to, but follow me.", "It is only a bug if it does not taste good.",
            "Quack means many things. This one means: well done.", "I sat on a file for three weeks. Nothing hatched.", "One leg, then the other leg. That is the whole secret.", "I dive. I come up. Something is different. It is the clock.", "The desktop cat looks at me strangely.", "Do not duck the question. Ask Help.", "If it looks like a button, click it.",
            "The best ideas come in the bath.", "My feathers are waterproof. Your keyboard is not. Careful with the tea.", "Quack quack. Sorry, that was private.", "V is for flying south. Ctrl+V is for paste.",
        ],
        stroked: &["Quack quack quack!", "Against the feathers? With them, please.", "That deserves a wiggle.", "Fluffy, am I not?", "I shall float on that all day.", "Wiggle wiggle.", "You have good hands for a goose.", "Hm-quack."],
        fed: &["Peas! Quack!", "Gobble gobble.", "You know what ducks like. Respect.", "Are there more in the pond?"],
        plays: &["Splash!", "It floats! I float! Everything floats!", "I caught it with my beak.", "Quack-tastic."],
    },
    Kind {
        id: "hedgehog", name: "Hedgehog", art: &HEDGEHOG, treat: "an apple", sound: ("Snuffle.", 540.0, 500.0), quick: 0.6,
        coats: &[("Brown", [0xf0d8b0, 0x7a5638, 0xfff4e0]), ("Blond", [0xfff0dc, 0xc8a070, 0xffffff]), ("Dark", [0xd8c0a0, 0x453830, 0xf0e4d4]), ("Autumn", [0xf4d0a8, 0xa84c28, 0xfff0dc])],
        names: &["Iggy", "Mecki", "Spike", "Nettle", "Thistle", "Bodo"],
        says: &[
            "I am prickly outside and nice inside.", "Snuffle, snuffle. Something smells of new files.", "When it is all too much, roll up for a minute. Breathe helps.", "Slowly. There is no hurry on this desktop.", "I sleep all winter. Your computer may, too: shut it down at night.", "A leaf stuck to me. I call it a sticky note.",
            "Good fences, good passwords.", "I walked all the way across the screen. It took a while. It was nice.", "Nobody ever stole anything from a hedgehog.", "It is evening. My morning. Good morning!", "Do not touch strange attachments. I do not either.", "I have six thousand spines and not one of them points at you.",
            "There is a quiet place behind the windows.", "Small and careful, that is how one gets old.", "Mushrooms? No. Icons.", "I read the whole Help. Chapter one is my favourite.", "Ball? I am one, if necessary.", "I collected some apples. The fruit. Only the fruit.", "Every path begins with a snuffle.",
            "Do not disturb is a setting. I love that setting.", "The night light is on. It is like dusk. Perfect.", "One thing after the other. Then a nap.", "If you are lost, go back to where the hedge was. Super+D shows the desktop.", "Shy? Me? … Hello.",
        ],
        stroked: &["With the spines, please, not against them.", "I unrolled for you. That is rare.", "Snuffle. That means thank you.", "Careful. Good. Very good.", "My belly is soft. That is a secret.", "Nobody ever does that.", "Hmmmm.", "You are braver than most."],
        fed: &["An apple! A whole one!", "Crunch. Snuffle. Crunch.", "I shall carry the rest home on my back.", "Very kind. Very crunchy."],
        plays: &["I roll! Look!", "Whoops, I pricked the ball.", "Round and round.", "That was fast. For me."],
    },
    Kind {
        id: "turtle", name: "Turtle", art: &TURTLE, treat: "a leaf", sound: ("…", 150.0, 140.0), quick: 0.35,
        coats: &[("Green", [0x8fcf4a, 0x3f8a3c, 0xd0dc8c]), ("Sea blue", [0x5ac0d0, 0x2c7a94, 0xc4e4d8]), ("Brown", [0xc8a060, 0x7c5a34, 0xe4d4a8]), ("Coral", [0xf08a78, 0xb04c50, 0xf8dcc0])],
        names: &["Schildi", "Tortuga", "Shelly", "Gustav", "Oma", "Moss"],
        says: &[
            "Hello. … I began to say that yesterday.", "I am one hundred and four. In my day we had one window.", "I carry my house with me. You have a USB stick.", "The hare is faster. The hare is also asleep.", "Take your time. The computer waits. That is what it is for.", "I remember every file. Slowly.", "Do it once and do it right. And then save it.",
            "Oh, the clock changed again.", "I started crossing the screen at breakfast.", "Patience is a program that runs in the background.", "Nothing is urgent. Some things are only loud.", "An old shell learns new tricks. Slowly.", "I have seen many updates. This one is good.", "It gets easier. Everything does.",
            "I withdraw into my shell now and then. The Terminal is one, too.", "Eat your greens.", "There is a beach among the wallpapers. I was born there.", "Look twice, click once.", "The sea is patient. The sun comes up. So does the desktop.", "You did more today than you think.", "I once raced a progress bar. It was very exciting.",
            "Rest is also work.", "When I was young, a megabyte was a lot.", "Write it down in the Journal. In fifty years you will be glad.",
        ],
        stroked: &["Oh. … That is nice.", "On the shell I feel it a minute later. … There it is.", "Thank you, young one.", "A little further back. No hurry.", "Mmmmmm.", "I shall remember this for eighty years.", "My shell shines now.", "You have patience. I like that."],
        fed: &["A leaf. … Excellent. … Leaf.", "I shall eat it by Thursday.", "Crisp. As in the old days.", "Thank you. I will save half."],
        plays: &["Wait. … Wait. … Got it!", "That was wild.", "I am out of breath. Give me a week.", "Did you see? I ran!"],
    },
];

/// What all of them know: things about the computer.
const TIPS: &[&str] = &[
    "Press the logo key and just type what you want.", "Drag a window to the edge and it fills half the screen.", "Lost something? Ctrl+Space finds it.", "Thrown away by mistake? The trash gives it back.", "F1 opens the help, wherever you are.", "You can have a sticky note: right-click the desktop.",
    "Tired eyes? Try Night light, near the clock.", "There are more programs in Get Programs. All free.", "Type 12*7 into Programs. It can count.", "The Print key takes a picture of the screen.", "Click the clock and you see the whole month.", "Logo and D shows the desktop, and hides it again.",
    "To Do remembers what you need from the shop.", "Your own photo can be the wallpaper: open it and press As wallpaper.", "The key F2 gives a file another name.", "Logo and L locks the screen when you go away.", "The dock can be at any side. Look into Settings, Dock.", "Alt+Tab goes from window to window.",
    "Double-click a window's title to make it large.", "The screen savers are in 3D. Try the aquarium.", "Piano shows you which keys to press.", "A backup today saves tears tomorrow.", "Something is too small? Settings, Desktop and text size.", "Wallpapers can change by themselves, every day.",
];

/// Something that fits the hour or the day.
fn of_the_hour() -> &'static [&'static str] {
    let t = sys::now();
    match (t.month, t.day, t.weekday, t.hour) {
        (11, 24..=26, ..) => &["Merry Christmas! I got you a wiggle.", "I ate a bit of the tinsel. Sorry.", "Is that present for me? It is the right size."],
        (11, 31, ..) | (0, 1, ..) => &["Happy New Year!", "New year, same good friend.", "Fireworks are fine on the screen. Outside they are too loud."],
        (9, 31, ..) => &["Boo!", "I am going as a bigger one of me.", "Something rustled in the trash."],
        (_, _, 5, 12..) => &["Friday! Nearly there.", "The weekend is so close I can smell it."],
        (_, _, 0 | 6, _) => &["It is the weekend. Do something nice.", "No alarm clock today? Good."],
        (_, _, _, 5..=8) => &["Good morning! Did you sleep well?", "So early! I admire that."],
        (_, _, _, 12..=13) => &["Lunch? Lunch.", "Have you eaten something?"],
        (_, _, _, 22..=23 | 0..=4) => &["It is late. Go to bed soon.", "Even the wallpaper is yawning.", "Tomorrow is another day. Save, and sleep."],
        _ => &["How is it going?", "I like it when you are here."],
    }
}

/// Frame 0 stands, 1 and 2 walk, 3 sleeps, 4 blinks.
pub fn picture(c: &mut Canvas, x: i32, y: i32, n: i32, k: &Kind, coat: usize, frame: usize, right: bool) {
    let [o, s, w] = k.coats[coat % k.coats.len()].1;
    let legs = &k.art.legs[if frame > 2 { 0 } else { frame }];
    for (j, row) in k.art.body.iter().chain(legs).enumerate() {
        for (i, ch) in row.bytes().enumerate() {
            let p = match ch {
                b'#' => 0x2a1d2e,
                b'o' => o,
                b's' => s,
                b'w' => w,
                b'e' if frame > 2 => mix(o, 0x2a1d2e, 170),
                b'e' => 0x16121c,
                b'p' => 0xe8798f,
                b'y' => 0xf5a030,
                _ => continue,
            };
            let i = if right { i as i32 } else { 15 - i as i32 };
            c.fill(Rect::new(x + i * n, y + j as i32 * n, n, n), p);
        }
    }
}

// --- one that lives on the desktop ----------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mood {
    Sit,
    Walk,
    Nap,
    /// After a ball.
    Play,
    Happy,
}
pub struct Pet {
    kind: &'static Kind,
    coat: usize,
    pub name: String,
    size: i32,
    /// 0 lazy, 1 as usual, 2 lively.
    temper: usize,
    /// How often it says something by itself: never, now and then, often.
    talks: usize,
    follows: bool,
    sounds: bool,
    x: f32,
    right: bool,
    mood: Mood,
    until: Instant,
    next: Instant,
    step: usize,
    says: Option<(Vec<String>, Instant)>,
    speak_at: Instant,
    last: Vec<&'static str>,
    ball: f32,
    strokes: u32,
    dice: Dice,
}

/// Those of the settings: the first one as chosen, and its friends.
pub fn of(s: &Settings) -> Vec<Pet> {
    if s.int("cat", 0) != 1 {
        return vec![];
    }
    let friends = s.int("pet_friends", 0).clamp(0, 2) as usize;
    let own = s.get("pet_kind", "cat");
    let first = KINDS.iter().position(|k| k.id == own).unwrap_or(0);
    (0..=friends)
        .map(|i| {
            // (friends are of another kind)
            let k = &KINDS[(first + [0, 2, 5][i]) % KINDS.len()];
            let coat = if i == 0 { s.int("pet_coat", 0).max(0) as usize } else { i };
            let name = s.get("pet_name", "");
            let name = if i == 0 && !name.is_empty() { name } else { k.names[i % k.names.len()].to_string() };
            Pet::new(k, coat, name, s, i)
        })
        .collect()
}

impl Pet {
    fn new(kind: &'static Kind, coat: usize, name: String, s: &Settings, i: usize) -> Pet {
        let now = Instant::now();
        let mut p = Pet {
            kind, coat, name, size: s.int("pet_size", 4).clamp(2, 6), temper: s.int("pet_temper", 1).clamp(0, 2) as usize, talks: s.int("pet_talk", 1).clamp(0, 2) as usize, follows: s.int("pet_follow", 0) == 1, sounds: s.int("pet_sound", 0) == 1,
            x: [0.55, 0.25, 0.8][i % 3], right: i == 1, mood: Mood::Sit, until: now + Duration::from_secs(4 + 2 * i as u64), next: now, step: 0, says: None, speak_at: now, last: vec![], ball: 0.5, strokes: 0, dice: Dice::new(),
        };
        p.speak_later();
        p
    }
    fn speak_later(&mut self) {
        let wait = [1 << 30, 150, 40][self.talks] + self.dice.roll([1, 200, 50][self.talks]) as u64;
        self.speak_at = Instant::now() + Duration::from_secs(wait);
    }
    /// Say one of these, not one it said a moment ago.
    fn say(&mut self, from: &[&'static str]) {
        // (when all of them were said already: any but the last one)
        let new: Vec<&'static str> = from.iter().copied().filter(|t| !self.last.contains(t)).collect();
        let other: Vec<&'static str> = from.iter().copied().filter(|t| self.last.last() != Some(t)).collect();
        let of = if !new.is_empty() { &new[..] } else if !other.is_empty() { &other[..] } else { from };
        let t = of[self.dice.roll(of.len())];
        self.last.push(t);
        if self.last.len() > 14 {
            self.last.remove(0);
        }
        let words = t.split(' ').count() as u64;
        self.says = Some((wrap(t, 240), Instant::now() + Duration::from_millis(3200 + 330 * words)));
        self.speak_later();
    }
    fn sound(&mut self, happy: bool) {
        if self.sounds {
            let (a, b) = (self.kind.sound.1, self.kind.sound.2);
            crate::more::two_tones(if happy { b } else { a }, if happy { a * 1.2 } else { b });
        }
    }
    fn mood(&mut self, m: Mood, seconds: u64) {
        self.mood = m;
        self.until = Instant::now() + Duration::from_secs(seconds);
        self.next = Instant::now();
    }
    /// Something is done with it: "stroke", "treat", "play", "tip", "talk", "sleep".
    pub fn act(&mut self, what: &str) {
        let k = self.kind;
        match what {
            "treat" => {
                self.say(k.fed);
                self.mood(Mood::Happy, 5);
                self.sound(true);
            }
            "play" => {
                self.ball = if self.x < 0.5 { 0.85 } else { 0.15 };
                self.say(k.plays);
                self.mood(Mood::Play, 12);
                self.sound(true);
            }
            "tip" => {
                self.say(TIPS);
                self.mood(Mood::Sit, 9);
            }
            "sleep" => {
                self.says = None;
                self.mood(Mood::Nap, 600);
            }
            "talk" => {
                let from = if self.dice.roll(4) == 0 { of_the_hour() } else { k.says };
                self.say(from);
                self.mood(Mood::Sit, 9);
            }
            _ => {
                self.strokes += 1;
                // first pleasure, then something to say, a tip now and then
                match self.strokes % 5 {
                    1 | 2 => self.say(k.stroked),
                    3 => {
                        let from = if self.dice.roll(3) == 0 { of_the_hour() } else { k.says };
                        self.say(from);
                    }
                    4 => self.say(k.says),
                    _ => self.say(TIPS),
                }
                self.mood(Mood::Happy, 6);
                self.sound(true);
            }
        }
    }
    /// What a right click offers.
    pub fn menu(&self) -> Vec<(String, &'static str)> {
        vec![
            (format!("Stroke {}", self.name), "stroke"),
            (format!("Give {} {}", self.name, self.kind.treat), "treat"),
            ("Play ball".into(), "play"),
            ("Say something".into(), "talk"),
            ("A tip, please".into(), "tip"),
            ("Good night".into(), "sleep"),
        ]
    }

    pub fn place(&self, a: Rect) -> Rect {
        let (w, h) = (16 * self.size, 12 * self.size);
        let hop = match self.mood {
            Mood::Happy if self.step % 2 == 1 => self.size * 2,
            Mood::Play if self.step % 2 == 1 => self.size,
            _ => 0,
        };
        Rect::new(a.x + 10 + ((a.w - w - 20).max(0) as f32 * self.x) as i32, a.bottom() - h - 2 - hop, w, h)
    }
    fn bubble(&self, a: Rect) -> Option<Rect> {
        let (lines, _) = self.says.as_ref()?;
        let q = self.place(a);
        let w = lines.iter().map(|t| text_width(t)).max().unwrap_or(0).max(text_width(&self.name)) + 24;
        let h = 17 * lines.len() as i32 + 32;
        Some(Rect::new((q.x + q.w / 2 - w / 2).clamp(a.x + 6, (a.right() - w - 8).max(a.x + 6)), a.bottom() - 12 * self.size - 6 * self.size - h - 6, w, h))
    }
    /// All the room it takes now.
    pub fn room(&self, a: Rect) -> Rect {
        let q = self.place(a);
        let mut z = Rect::new(q.x - 4, a.bottom() - 19 * self.size - 14, q.w + 14, 19 * self.size + 14);
        if self.mood == Mood::Play {
            z = z.or(self.ball_box(a));
        }
        self.bubble(a).map_or(z, |b| z.or(Rect::new(b.x, b.y, b.w + 4, b.h + 18)))
    }
    fn ball_box(&self, a: Rect) -> Rect {
        let n = 5 * self.size;
        Rect::new(a.x + 10 + ((a.w - n - 20).max(0) as f32 * self.ball) as i32, a.bottom() - n - 2 - [0, 3, 5, 3][self.step % 4] * self.size * 2, n, n + 12 * self.size)
    }

    /// Whether it looks different now. `away`: nobody has touched anything for
    /// a while; `pointer`: where that is; `quiet`: it should not begin to talk.
    pub fn tick(&mut self, a: Rect, away: bool, pointer: (i32, i32), quiet: bool) -> bool {
        let now = Instant::now();
        if now < self.next {
            return false;
        }
        let quick = self.kind.quick * [0.7, 1.0, 1.4][self.temper];
        self.next = now
            + Duration::from_millis(match self.mood {
                Mood::Walk => 140,
                Mood::Play => 90,
                Mood::Happy => 220,
                _ => 500,
            });
        let mut new = false;
        if self.says.as_ref().is_some_and(|s| s.1 <= now) {
            self.says = None;
            new = true;
        }
        if now >= self.speak_at {
            self.speak_later();
            if !quiet && !away && self.mood != Mood::Nap {
                let which = self.dice.roll(10);
                self.say(if which < 2 { TIPS } else if which < 4 { of_the_hour() } else { self.kind.says });
                self.sound(false);
                new = true;
            }
        }
        // towards the pointer, when that is near the ground
        let to = (pointer.0 - a.x - 10 - 8 * self.size) as f32 / (a.w - 16 * self.size - 20).max(1) as f32;
        let chase = self.follows && !away && pointer.1 > a.bottom() - 220 && (to - self.x).abs() > 0.05 && matches!(self.mood, Mood::Sit | Mood::Walk) && self.says.is_none();
        if chase {
            self.right = to > self.x;
            self.mood = Mood::Walk;
            self.until = now + Duration::from_secs(1);
        }
        if now >= self.until {
            let roll = self.dice.roll(10);
            let (nap, walk) = [(6, 8), (3, 7), (1, 7)][self.temper];
            self.mood = if away || roll < nap { Mood::Nap } else if roll < walk { Mood::Walk } else { Mood::Sit };
            self.right = if self.x < 0.15 { true } else if self.x > 0.85 { false } else { self.dice.roll(2) == 0 };
            self.until = now + Duration::from_secs(match self.mood { Mood::Walk => 3, Mood::Nap => 20, _ => 6 } + self.dice.roll(8) as u64);
            new = true;
        }
        self.step += 1;
        let wide = a.w.max(200) as f32;
        match self.mood {
            Mood::Walk => {
                self.x += if self.right { 6.0 } else { -6.0 } * quick / wide;
                if !(0.0..=1.0).contains(&self.x) {
                    self.x = self.x.clamp(0.0, 1.0);
                    self.right = !self.right;
                }
                true
            }
            Mood::Play => {
                self.right = self.ball > self.x;
                self.x = (self.x + if self.right { 16.0 } else { -16.0 } * quick.max(0.6) / wide).clamp(0.0, 1.0);
                if (self.ball - self.x).abs() < 0.035 {
                    // it kicks the ball away again
                    self.ball = if self.right { 0.98 - 0.3 * (self.dice.roll(100) as f32 / 100.0) } else { 0.02 + 0.3 * (self.dice.roll(100) as f32 / 100.0) };
                    if (self.ball - self.x).abs() < 0.12 {
                        self.ball = 1.0 - self.ball;
                    }
                }
                true
            }
            Mood::Happy => true,
            Mood::Nap => new || self.step % 2 == 0,
            // it blinks now and then
            Mood::Sit => new || self.step % 9 < 2,
        }
    }

    pub fn draw(&self, c: &mut Canvas, a: Rect, l: &Look) {
        let q = self.place(a);
        if !self.room(a).hits(c.clip()) {
            return;
        }
        let n = self.size;
        c.shade(Rect::new(q.x + 2 * n, a.bottom() - 4, q.w - 4 * n, 4), 0, 90);
        if self.mood == Mood::Play {
            let b = self.ball_box(a);
            let b = Rect::new(b.x, b.y, 5 * n, 5 * n);
            c.round(b, 2 * n, 0x2a1d2e);
            c.round(b.inset(n.min(2)), 2 * n, l.accent);
            c.fill(Rect::new(b.x + n, b.y + 2 * n, 3 * n, n), 0xffffff);
        }
        let frame = match self.mood {
            Mood::Walk | Mood::Play => 1 + self.step % 2,
            Mood::Nap => 3,
            Mood::Sit if self.step % 9 == 0 => 4,
            Mood::Happy if self.step % 4 > 1 => 4,
            _ => 0,
        };
        picture(c, q.x, q.y, n, self.kind, self.coat, frame, self.right);
        if self.mood == Mood::Nap {
            for i in 0..1 + (self.step / 2 % 3) as i32 {
                c.text(q.x + q.w / 2 + i * 9, q.y - 2 - i * 9, "z", l.glow);
            }
        }
        if self.mood == Mood::Happy {
            for i in 0..3 {
                let up = (self.step as i32 * 3 + i * 7) % 20;
                let (x, y) = (q.x + q.w / 2 - 12 + i * 11, a.bottom() - 12 * n - 4 - up);
                for (dx, dy, w) in [(0, 0, 2), (4, 0, 2), (-1, 1, 8), (-1, 2, 8), (0, 3, 6), (1, 4, 4), (2, 5, 2)] {
                    c.fill(Rect::new(x + dx, y + dy, w, 1), 0xf0506a);
                }
            }
        }
        if let (Some(b), Some((lines, _))) = (self.bubble(a), &self.says) {
            c.chip_line(b, crate::desk::rim(l), l.panel);
            let x = (q.x + q.w / 2).clamp(b.x + 12, b.right() - 14);
            for i in 0..7 {
                c.fill(Rect::new(x - 6 + i, b.bottom() - 1 + i, 13 - 2 * i, 1), crate::desk::rim(l));
                if i < 6 {
                    c.fill(Rect::new(x - 5 + i, b.bottom() - 1 + i, 11 - 2 * i, 1), l.panel);
                }
            }
            c.text(b.x + 12, b.y + 7, &self.name, l.accent);
            for (i, t) in lines.iter().enumerate() {
                c.text(b.x + 12, b.y + 24 + 17 * i as i32, t, l.text);
            }
        }
    }
}

// --- their page in Settings -----------------------------------------------------------------------------------
type Row = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]);
const ROWS: [Row; 7] = [
    ("pet_size", "How large", "4", &[("2", "Tiny"), ("3", "Small"), ("4", "Medium"), ("6", "Large")]),
    ("pet_temper", "Temperament", "1", &[("0", "Sleepy"), ("1", "As it comes"), ("2", "Lively")]),
    ("pet_talk", "Says something", "1", &[("0", "When stroked"), ("1", "Now and then"), ("2", "Often")]),
    ("pet_friends", "Friends", "0", &[("0", "None"), ("1", "One"), ("2", "Two")]),
    ("pet_follow", "Comes to the pointer", "0", &[("0", "No"), ("1", "Yes")]),
    ("pet_sound", "Sounds", "0", &[("0", "Off"), ("1", "On")]),
    ("", "", "", &[]),
];

pub struct PetPage {
    on: bool,
    kind: usize,
    coat: usize,
    name: Field,
    named: bool,
    v: Vec<String>,
    top: i32,
    asks: Vec<Ask>,
    step: usize,
    next: Instant,
}
const HEAD: i32 = 66;

impl PetPage {
    pub fn new(s: &Settings) -> PetPage {
        let own = s.get("pet_kind", "cat");
        PetPage {
            on: s.int("cat", 0) == 1,
            kind: KINDS.iter().position(|k| k.id == own).unwrap_or(0),
            coat: s.int("pet_coat", 0).max(0) as usize,
            name: Field::new(&s.get("pet_name", "")),
            named: false,
            v: ROWS.iter().map(|r| if r.0.is_empty() { String::new() } else { s.get(r.0, r.2) }).collect(),
            top: 0,
            asks: vec![],
            step: 0,
            next: Instant::now(),
        }
    }
    fn set(&mut self, k: &'static str, v: String) {
        self.asks.push(Ask::Set(k, v));
    }
    fn animal(i: i32, r: Rect) -> Rect {
        let w = (r.w - 28 - 7 * 6) / 8;
        Rect::new(14 + i * (w + 6), HEAD + 62, w, 78)
    }
    fn coat_box(i: i32) -> Rect {
        Rect::new(150 + i * 60, HEAD + 156, 54, 44)
    }
    fn choice(row: i32, i: i32) -> Rect {
        Rect::new(190 + i * 116, HEAD + 256 + row * 40, 112, 30)
    }
    const NAME: Rect = Rect::new(150, HEAD + 212, 220, 32);
    const SWITCH: Rect = Rect::new(14, HEAD + 12, 200, 40);
}

impl Native for PetPage {
    fn title(&self) -> String {
        "Desktop pet".into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 570)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let k = &KINDS[self.kind];
        let b = Rect::new(r.x, r.y + HEAD, r.w, (r.h - HEAD).max(0));
        let old = c.push_clip(b);
        let o = r.shift(0, -self.top);
        let q = PetPage::SWITCH.shift(o.x, o.y);
        c.text(q.x + 58, q.y + 12, if self.on { "It is on your desktop" } else { "Nobody lives on your desktop" }, l.text);
        let s = Rect::new(q.x + 2, q.y + 9, 44, 22);
        c.round(s, 10, if self.on { l.accent } else { mix(l.panel, l.text, 80) });
        c.round(Rect::new(if self.on { s.right() - 20 } else { s.x + 2 }, s.y + 2, 18, 18), 8, if self.on { l.on_accent } else { l.panel });
        for (i, a) in KINDS.iter().enumerate() {
            let q = PetPage::animal(i as i32, r).shift(o.x, o.y);
            let on = i == self.kind;
            c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
            c.chip_in(q, if on { 2 } else { 1 }, if on { mix(l.panel, l.accent, 60) } else { mix(l.panel, l.text, 14) });
            picture(c, q.x + q.w / 2 - 24, q.y + 12 - if on && self.step % 6 == 1 { 3 } else { 0 }, 3, a, if on { self.coat } else { 0 }, if on { [0, 1, 0, 2, 0, 4][self.step % 6] } else { 0 }, true);
            c.text_center(Rect::new(q.x, q.bottom() - 24, q.w, 18), a.name, if on { l.accent } else { l.text });
        }
        c.text(o.x + 18, o.y + HEAD + 171, "Its coat", l.text);
        for (i, _) in k.coats.iter().enumerate() {
            let q = PetPage::coat_box(i as i32).shift(o.x, o.y);
            let on = i == self.coat % k.coats.len();
            c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
            c.chip_in(q, if on { 2 } else { 1 }, mix(l.panel, l.text, 30));
            picture(c, q.x + 11, q.y + 9, 2, k, i, 0, true);
        }
        c.text(o.x + 158 + 60 * k.coats.len() as i32, o.y + HEAD + 171, k.coats[self.coat % k.coats.len()].0, l.dim);
        c.text(o.x + 18, o.y + HEAD + 220, "Its name", l.text);
        let f = PetPage::NAME.shift(o.x, o.y);
        self.name.draw(c, f, l, self.named);
        if self.name.text.is_empty() {
            c.text(f.x + 14, f.y + 8, k.names[0], l.dim);
        }
        c.text_fit(f.right() + 14, f.y + 8, r.right() - f.right() - 30, &format!("Likes {}. Says \"{}\"", k.treat, k.sound.0), l.dim);
        for (i, (key, label, _, v)) in ROWS.iter().enumerate().filter(|(_, r)| !r.0.is_empty()) {
            let _ = key;
            c.text(o.x + 18, o.y + HEAD + 264 + 40 * i as i32, label, l.text);
            for (n, (id, t)) in v.iter().enumerate() {
                button(c, PetPage::choice(i as i32, n as i32).shift(o.x, o.y), t, l, *id == self.v[i]);
            }
        }
        c.set_clip(old);
        let high = 256 + 6 * 40 + 10;
        scroll_mark(c, Rect::new(r.right() - 11, b.y + 6, 7, b.h - 12), self.top, b.h, high, l);
        crate::tune::head(c, r, l, "Settings:Pet", "Desktop pet", "Click it to stroke it, right-click it for more");
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Esc => self.asks.push(Ask::Close),
            Sym::Enter | Sym::Tab => {
                self.named = !self.named;
            }
            _ if self.named => {
                if self.name.text.len() > 18 && matches!(k.sym, Sym::Char(_)) {
                    return true;
                }
                if !self.name.key(k) {
                    return false;
                }
                let n = self.name.get().trim().to_string();
                self.set("pet_name", n);
            }
            Sym::Left | Sym::Right => {
                let n = KINDS.len();
                self.kind = (self.kind + if k.sym == Sym::Left { n - 1 } else { 1 }) % n;
                self.coat = 0;
                self.set("pet_coat", "0".into());
                self.set("pet_kind", KINDS[self.kind].id.into());
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => {
                self.top = (self.top + n * 12).clamp(0, (506 - (r.h - HEAD)).max(0));
                return true;
            }
            Mouse::Down(1) | Mouse::Double => {}
            _ => return false,
        }
        if y < HEAD {
            if x < 56 {
                self.asks.push(Ask::Close);
            }
            return true;
        }
        let y = y + self.top;
        self.named = PetPage::NAME.contains(x, y);
        if self.named {
            self.name.click(x - PetPage::NAME.x, PetPage::NAME.w);
        } else if PetPage::SWITCH.contains(x, y) {
            self.on = !self.on;
            self.set("cat", if self.on { "1" } else { "0" }.into());
        } else if let Some(i) = (0..KINDS.len()).find(|i| PetPage::animal(*i as i32, r).contains(x, y)) {
            if i != self.kind {
                (self.kind, self.coat) = (i, 0);
                self.set("pet_coat", "0".into());
                self.set("pet_kind", KINDS[i].id.into());
            }
            if !self.on {
                self.on = true;
                self.set("cat", "1".into());
            }
        } else if let Some(i) = (0..KINDS[self.kind].coats.len()).find(|i| PetPage::coat_box(*i as i32).contains(x, y)) {
            self.coat = i;
            self.set("pet_coat", i.to_string());
        } else {
            for (row, (k, _, _, v)) in ROWS.iter().enumerate().filter(|(_, r)| !r.0.is_empty()) {
                if let Some(i) = (0..v.len()).find(|i| PetPage::choice(row as i32, *i as i32).contains(x, y)) {
                    self.v[row] = v[i].0.into();
                    self.set(k, v[i].0.into());
                }
            }
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.next > Instant::now() {
            return false;
        }
        self.next = Instant::now() + Duration::from_millis(320);
        self.step += 1;
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        self.named && {
            self.name.insert(t);
            true
        }
    }
    fn open(&mut self, _: &Path) -> bool {
        true
    }
    fn dump(&self) -> String {
        format!("{} {} {:?}", self.on, KINDS[self.kind].id, self.v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::LOOKS;

    #[test]
    fn every_animal_is_drawn_and_has_much_to_say() {
        let mut all: Vec<&str> = vec![];
        for k in KINDS {
            assert!(k.art.body.iter().chain(k.art.legs.iter().flatten()).all(|r| r.len() == 16 && r.bytes().all(|b| b"#oswepy.".contains(&b))), "{}", k.id);
            assert!(k.says.len() >= 24 && k.stroked.len() >= 8 && k.fed.len() >= 4 && k.plays.len() >= 4 && k.coats.len() >= 4, "{}", k.id);
            all.extend(k.says.iter().chain(k.stroked).chain(k.fed).chain(k.plays).copied());
            // the font has every letter, and a bubble stays small
            assert!(all.iter().all(|t| wrap(t, 240).len() <= 5), "{}", k.id);
        }
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "something is said by two of them");
    }

    #[test]
    fn they_stay_on_the_desktop() {
        let a = Rect::new(56, 0, 584, 400);
        for (i, k) in KINDS.iter().enumerate() {
            let mut p = Pet::new(k, 1, "Bo".into(), &Settings::load(), i);
            for n in 0..300 {
                p.next = Instant::now();
                if n % 40 == 0 {
                    p.act(["stroke", "treat", "play", "tip", "talk", "sleep", "stroke", "stroke"][n / 40]);
                    p.next = Instant::now();
                }
                p.tick(a, false, (300, 390), false);
                let q = p.place(a);
                assert!(q.x >= a.x && q.right() <= a.right() && q.bottom() <= a.bottom(), "{} {:?}", k.id, q);
                p.draw(&mut Canvas::new(640, 400), a, &LOOKS[0]);
            }
        }
    }

    #[test]
    fn nothing_is_said_twice_in_a_row() {
        let mut p = Pet::new(&KINDS[0], 0, "Bo".into(), &Settings::load(), 0);
        let mut last = vec![];
        for _ in 0..60 {
            p.act("talk");
            let now = p.says.as_ref().unwrap().0.clone();
            assert_ne!(now, last);
            last = now;
        }
    }
}
