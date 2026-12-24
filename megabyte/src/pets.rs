//! Animals that live on the desktop: they walk about, sleep, play, want to be
//! stroked, climb onto windows with ladders, and know a thing or two. And their
//! page in Settings.
use crate::edit::Field;
use crate::games::Dice;
use crate::gfx::{mix, text_width, wrap, Canvas, Color, Rect};
use crate::keys::{Key, Sym};
use crate::look::{Look, Settings};
use crate::natives::{button, scroll_mark, Ask, Mouse, Native};
use crate::sys;
use crate::voice::{self, What};
use crate::window::{SHADOW, TITLE_H};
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

/// What it gets to eat: 8 x 6 pixels, o its colour, s w darker and lighter, g a
/// leaf, b a stalk, e an eye.
struct Food {
    colour: Color,
    art: [&'static str; 6],
}

/// A coat: the name and its three colours.
type Coat = (&'static str, [Color; 3]);
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    art: &'static Art,
    pub coats: &'static [Coat],
    food: Food,
    /// What it likes to eat, and what one hears (its voice is in voice.rs).
    treat: &'static str,
    sound: &'static str,
    names: &'static [&'static str],
    /// Steps a second, more or less.
    quick: f32,
    says: &'static [&'static str],
    stroked: &'static [&'static str],
    fed: &'static [&'static str],
    plays: &'static [&'static str],
    /// On a ladder, and when it is up there.
    climbs: &'static [&'static str],
    high: &'static [&'static str],
}

pub const KINDS: &[Kind] = &[
    Kind {
        food: Food { colour: 0x7fb4d8, art: ["........", ".####..#", "#oooo#o#", "#eoowoo#", "#oooo#o#", ".####..#"] },
        id: "cat", name: "Cat", art: &CAT, treat: "a little fish", sound: "Meow!", quick: 1.0,
        coats: &[("Ginger", [0xf0a04b, 0xc9702f, 0xfff3dc]), ("Black and white", [0x3a3644, 0x24202c, 0xffffff]), ("Grey", [0x9aa0b0, 0x6f7588, 0xe8ecf4]), ("White", [0xf4f0ea, 0xd4cdc4, 0xffffff]), ("Cream", [0xf0e0c8, 0x8a6a52, 0xfff8ec])],
        names: &["Mochi", "Luna", "Tiger", "Minka", "Pixel", "Frieda"],
        says: &[
            "I opened a window once. Now I sit in it.", "The mouse here does not taste of anything. I checked.", "Save now and then. Ctrl+S! I would, if I had thumbs.",
            "I am not sleeping. I am looking at the inside of my eyelids.", "Is that box empty? It is mine now.", "Looks has a night flight over a city as a screen saver. No mice there, though.",
            "I walked over the keyboard. You are welcome.", "Alt+Tab goes from window to window. I go from lap to lap.", "Curiosity did not kill anybody. It found the settings.",
            "I pushed a file off the desktop. It was in my way.", "The four little squares near the clock are four desktops. I sleep on all of them.", "Five more minutes. Or hours.",
            "I knocked, but nobody opened the door. Then I did not want to go in.", "Dogs come when they are called. I take a message.", "That cursor moves very suspiciously.",
            "If I fits, I sits. That is not grammar, that is a rule.", "Sunbeam at the lower left. I was here first.", "My to-do list: nap, nap, supervise, nap.", "You may continue working. I allow it.",
            "I dreamed of tuna. The folder Pictures has none.", "Everything on this screen belongs to me. You may use it.", "Red dot? Where? WHERE?", "I have nine lives and one backup. You?",
            "The Journal has a face for today. Mine is always the smug one.", "I sat on the warm part of the computer. It is mine now.", "I looked out of the window. It was a different window. Still good.",
            "Three in the morning is the best time to run. Remember that.", "There was a noise. I will stare at the corner until it confesses.", "I am liquid. Watch me fit into that corner.",
            "You moved a window. I had plans for that window.", "Paws are better than hands. Name one thing a hand can do quietly.", "I brought you something. It was a semicolon.", "My tail and I are not speaking today.",
            "I heard a tin being opened. In another country, maybe.", "Somebody drew a paw print in Pixel Paint. It was very realistic. It was me.", "I left some hair on your favourite window. You are welcome.",
            "If you cannot find me, I am behind you. I am always behind you.", "Everything is a scratching post if you believe in yourself.", "I do not chase the pointer. I escort it.",
            "I practised looking innocent. How is this?", "There is a fish in the aquarium screen saver that knows me.", "A closed door is an insult.", "I licked one paw. The other three can wait until tomorrow.",
            "You blinked slowly. I saw that. I like you, too.", "I once caught a leaf. They still talk about it.", "Do not look at me while I look at you.", "My whiskers say it will be a good day. They are never wrong.",
            "I would help, but I am sitting.", "The best seat is always the one you just left.", "I sorted your papers. They are on the floor now.", "No, I did not break it. It was like that when I pushed it.",
            "Quiet, please. I am plotting something soft.", "Birdsong is only a menu that is read aloud.", "You have been working for ages. My bowl has noticed.",
            "I went to the left. Then to the right. The left was better.", "A blanket fort is just a folder for people.", "I can hear you thinking. Think quieter.", "I knead this wallpaper. It needed it.",
            "Water tastes best out of your glass.", "Stretch like me: front, back, yawn. Now you feel better.",
        ],
        stroked: &[
            "Purrrrr.", "A little to the left. Yes. There.", "Behind the ear, please.", "Do not stop.", "You may do that for exactly nine more seconds.", "Prrrr… you will do.", "That is enough. No, wait. Go on.",
            "My engine is running.", "Yes, there. No, there. Yes.", "Chin, please. The chin is open today.", "My paws are making biscuits all by themselves.", "I rolled over. That is not an invitation. It is a test.",
            "You smell like someone I would live with.", "Prrrrt?", "Slowly. I am old money.", "I will allow one more. And one more after that.", "My ears are sold separately. Be gentle.",
            "Hrrrrrrrrrr. That was not me. That was a tractor.", "You are now covered in me. Good.", "Do that again and I will tell you a secret.",
        ],
        fed: &[
            "Fish! You remembered!", "Is there a second one?", "Acceptable.", "I shall not scratch the wallpaper today.", "I smelled it before you thought of it.", "I ate the head first. It is tradition.",
            "This is the good kind. Remember the tin.", "Fine. We can be friends until dinner.", "I shall look at my empty bowl until you understand.", "Mmmmrow. Nom.", "That was a sample, I assume?",
            "I would have shared. No. I would not have.",
        ],
        plays: &[
            "Got it! Did you see that?", "It was the ball's fault.", "Now I need a nap.", "I let it win.", "I missed on purpose.", "It is under the sofa now. It lives there.", "Pounce! Wiggle first, then pounce.",
            "The ball looked at me first.", "I have claws and I am not afraid to use them on this ball.", "Dead ball. Next, please.", "I played for eleven whole seconds. A record.", "Did it squeak? I heard a squeak.",
        ],
        climbs: &[
            "A ladder. Finally somebody thought of my needs.", "I could jump up there. I choose not to.", "Up is my favourite direction.", "Hold it still. I said still.", "Eight rungs, nine lives. The numbers are fine.",
            "That edge up there has my name on it.",
        ],
        high: &[
            "From up here you all look like mice.", "This is my window. The one under me is yours.", "I can see your whole screen. We should talk about that email.", "High place. Good place. My place.",
            "Do not close this window. I am warm.", "I shall come down when I feel like it. Or never.", "Look, no ladder. How do I get down? Not that I am asking.", "Something up here wants to be pushed off.",
        ],
    },
    Kind {
        food: Food { colour: 0xe0b070, art: ["........", ".##..##.", "#oo##oo#", "#owwooo#", "#oo##oo#", ".##..##."] },
        id: "dog", name: "Dog", art: &DOG, treat: "a biscuit", sound: "Woof!", quick: 1.35,
        coats: &[("Brown", [0xb8763c, 0x7a4a24, 0xf4e0c0]), ("Golden", [0xe8b860, 0xb88838, 0xfff0d0]), ("Black", [0x3c3a46, 0x26242e, 0xb8785a]), ("White with spots", [0xf4f0ea, 0x4a4450, 0xffffff])],
        names: &["Bello", "Rex", "Bruno", "Lucky", "Daisy", "Waldi"],
        says: &[
            "You are back! You were gone for a whole minute!", "Is it walk time? Is it now? Now?", "I guarded the desktop. Nobody took anything.", "Who is a good computer? You are!", "I found a stick. It says USB on it.",
            "You type so well. I am proud of you.", "I buried a file. Ctrl+Space sniffs it out again.", "The postman came. It was only an email. I barked anyway.", "Best day ever! Same as yesterday!",
            "I chased my tail. It was behind me the whole time.", "Take a break! Breaks are walks. Walks are the best.", "I like all of your windows. This one most. And that one.",
            "If you throw something away I can bring it back. So can the trash.", "A squirrel! No. An icon. Sorry.", "I know sit, stay, and Ctrl+S.", "You smell of cookies. Did the browser give you some?",
            "Let me help! What are we doing?", "My friend the cat says hello. She did not, but she meant it.", "Weather says sun. That means: ball!", "Did you drink some water today? I did. From the big bowl.",
            "I am a very good listener. Biscuit? I heard biscuit.", "Everything is better together. Even spreadsheets.", "I will wait here. I am good at waiting. Are you done?",
            "I dug a hole in the wallpaper. Just kidding!", "I sniffed every icon. The folder smells the most interesting.", "Did you say walk? Somebody said walk. It might have been me.",
            "I have a new plan. The plan is: everything, together, now!", "Your shoe is safe. Do not ask about the other one.", "I barked at the screen saver. It left. I won!",
            "Whatever you are doing, you are doing it great.", "I love Mondays! And Tuesdays! What is after Tuesday?", "The clock says it is time. It says that all day!", "I rolled in something. It was only the wallpaper.",
            "You threw a file into the trash. Should I fetch it?", "I put my head on your desk. That means hello.", "Is that your lunch? Is it a sharing lunch?", "Somebody is at the door! No. That was the music.",
            "I dreamed I was running. My legs did it, too.", "My ears go up when you type fast. Did you see?", "One ear up means question. Two ears up means biscuit.", "I learned a new trick: I look at you until you smile.",
            "There is a ball in the Bricks game! Why did nobody tell me?", "I made a friend. It is you. I make it again every day.", "When it rains, we could go out. When it does not, we also could!",
            "I will keep your feet warm. That is my real job.", "I would never read your Journal. Is there a page about me?", "The vacuum cleaner is not in this computer. I checked. Twice.",
            "Good news! I found my tail again!", "You sighed. Do you need a dog? I have one. It is me.", "You can do it. And if not, we go outside.", "I know forty smells of you. This is a nice one.",
            "Can I have the sofa? Can I have half of it? Can I have you on it?", "I heard the word park. Even in parking.", "I was good today. I thought somebody should know.", "Bones, balls and you. Not in that order.",
            "If you lose your way, follow me! I am also lost, but happily.", "Sometimes I just sit here and like you.", "Your chair turned. Are we leaving? We are leaving!",
            "I drank the whole bowl. Now I have to tell you something.", "Every stranger is a friend I have not sniffed yet.",
        ],
        stroked: &[
            "More! More! More!", "Oh yes. Belly too?", "My leg does that by itself!", "You are my favourite. Everybody is. But you more.", "Wag wag wag wag.", "I love this. I love you. I love that chair.", "Again?",
            "This is the best hand in the world.", "Yes yes yes yes yes.", "I leaned on you so hard that I fell over. Worth it.", "Ears! You did the ears! Nobody does the ears like you!",
            "My tail knocked something down. Keep going!", "I will remember this until supper!", "Do not stop, my person.", "Belly is open. Belly is open all day.", "Happy sigh. Hmmmmpf.", "Paw. Here. For you. Take it.",
            "This one goes in the book of good days.", "I closed my eyes so I can feel it better.", "You have two hands! Use both!",
        ],
        fed: &[
            "BISCUIT!", "For me? All of it?", "Gone. What biscuit? Is there another?", "Best. Snack. Ever. Again.", "I did not chew it. I do not know what it was. It was wonderful!", "Crumbs count! I found six!",
            "Did the cat get one? Not that I mind. I mind a little.", "I sat before you asked! Look how I sat!", "Crunch! That is my favourite sound after your voice.", "I will bury this one for you. As a present.",
            "Biscuit time is the best time of the biscuit.", "You are a very good person. The best person. Any more?",
        ],
        plays: &[
            "Throw it! Throw it! Throw it!", "I have it! You want it? You cannot have it. Here.", "That was the best ball of my life.", "Once more! And then once more!",
            "You pretend to throw it. I pretend to believe you. Then I really believe you.", "Got it! Now it is wet! Here!", "It bounced! It bounced again! Did you see it bounce?", "I ran so fast that I passed it.",
            "Bring it back? Why? It is here now!", "My ball. Your ball. Our ball!", "I could do this until tomorrow. Tomorrow, too!", "Off the left ear! Goal!",
        ],
        climbs: &[
            "A ladder! It is like a stick, but many sticks!", "You go up? I go up! Nobody else goes up? I go up!", "I have never done this before! I love doing this!", "Paw, paw, paw, paw. How many paws have I got?",
            "Is there a biscuit up there? There could be a biscuit up there!", "Look at me! Look! Are you looking?",
        ],
        high: &[
            "I can see the whole park from here! It is a wallpaper, but still!", "I guard this window now. Nobody gets in. Unless they have a biscuit.", "Hello down there! I miss you already!",
            "I am the tallest dog on this computer!", "Is this a sofa? It feels like a sofa. Am I allowed on it?", "The wind in my ears! It is the fan! I love it!", "If you drag the window we go for a ride! Do it!",
            "I am very high up and very brave and please watch me.",
        ],
    },
    Kind {
        food: Food { colour: 0xaebccc, art: ["........", "........", ".#####.#", "#eoooo#o", "#wwwwooo", ".#####.#"] },
        id: "penguin", name: "Penguin", art: &PENGUIN, treat: "a sardine", sound: "Honk!", quick: 0.7,
        coats: &[("Black and white", [0x2a2e44, 0x1a1c2c, 0xffffff]), ("Blue", [0x3f6fb0, 0x2a4c80, 0xf4f8ff]), ("Grey, still small", [0x9aa4b4, 0x707a8c, 0xf0f2f6]), ("Pink", [0xd8789a, 0xa85272, 0xfff0f4])],
        names: &["Pip", "Frost", "Waddle", "Pablo", "Snow", "Olga"],
        says: &[
            "I am always dressed for the occasion.", "I would run, but then I would fall. So I waddle.", "Your computer is nicely cool. Well done.", "Do you know who invented sliding? We did.",
            "This whole system has something of a penguin in it.", "I tried to fly. Then I tried the screen saver. That flies.", "Look at Northern lights, the wallpaper. That is my street.",
            "Frost is a fine look. I am not biased.", "In a storm we stand close together. Try it with your backups.", "An iceberg shows a tenth of itself. Right-click shows the rest.",
            "I counted the fish in Under water. Fifteen. I want them all.", "Slow and steady gets there as well. With style.", "One egg, one job. Do one thing at a time.",
            "It is warm in here. Is something busy? System Monitor knows.", "My bow tie? I was born with it.", "South is down. On this screen, too.", "Huddle up! That means: save your work.",
            "I once walked seventy miles for dinner. You click.", "Brrr. Lovely.", "Weather says snow? Pack nothing. Go!", "I have no knees. That is not true, but people say so.", "A penguin in a library whispers: honk.",
            "If it slides, it glides.", "Nobody has ever been sad while watching me walk.", "I waddled eleven steps. That is a marathon in my league.", "Black goes with white. I shall not discuss fashion further.",
            "The secret of diving is to stop talking first.", "You may call it a crowd. I call it central heating.", "I have been told I walk like a sentence with too many commas.",
            "A fish a day. The doctor did not say how large.", "There is ice, there is snow, and there is slush. We do not talk about slush.", "I do have an inside voice. HONK. That was not it.",
            "The fan is spinning. A gentle breeze from home.", "Wings are not only for flying. Mine are for balance and drama.", "I proposed to somebody with a pebble once. It was a very good pebble.",
            "If you fall, make it look like a slide.", "My cousin lives in a zoo. He says the catering is excellent.", "I queue very well. It is in our blood.", "Winter is not coming. Winter is where I left my scarf.",
            "I attended a meeting today. I was the only one dressed for it.", "Forty below is brisk. Fifty below is a sweater.", "Cold flippers, warm heart.", "Please close the fridge. No, wait. Let me in first.",
            "I could swim to the edge of this screen and back before lunch.", "Everybody looks alike to you? We know each other by voice. Hello, you.", "I took the scenic route. There is only ice, but it is scenic ice.",
            "Beware of the leopard seal. And of links with too many numbers.", "I stood still for two months once. Your update takes four minutes. Relax.", "The first one into the water is brave. The second one is clever.",
            "I like the clock. It also stands in one place and is respected.", "A good pebble is hard to find. So is a good password. Keep both.", "My feet are orange. It is the only wild thing about me.",
            "Do not run on the ice. Do not run at all, if you ask me.", "I looked up the word flight. It said: see airport.", "Tuxedo on, nowhere to go. A perfect evening.",
            "The sun sets for months where I come from. We bring books.", "I sorted my fish by size. Then I sorted them by eating them.", "Balance is everything. I say that as somebody shaped like a bottle.",
            "It is nice to be somewhere where nobody is a seal.", "You look like you need a good huddle.",
        ],
        stroked: &[
            "Honk honk.", "Careful with the suit.", "Warm hands. Unusual. Nice.", "I shall lean on you a little.", "Flap flap flap!", "You may join the colony.", "My feet are doing the happy dance.", "Hm. Yes. Very good.",
            "Smooth on the outside. Four layers underneath.", "One moment, my flipper has gone soft.", "I am waterproof, but this gets through.", "In my colony this counts as an engagement.",
            "Honk. That was a small one, for you.", "You may straighten my tie.", "The back of the neck. I cannot reach it. Look at my arms.", "A dignified thank you. HONK HONK HONK.",
            "I shall stand here a little longer. By chance.", "That is the first warm thing I approve of.", "My feathers are all in place again. How kind.", "I waddled over for this and I regret nothing.",
        ],
        fed: &[
            "Sardine! Straight down.", "Glup.", "Fresh! You have taste.", "Another one, for the egg.", "It still tasted of the sea. I had a moment.", "Head first, always. We are not savages.",
            "I threw it up in the air and caught it. Did you see? You blinked.", "Is there a wine list?", "I shall save this one. No. I have already not saved it.", "Excellent temperature. Compliments to the fridge.",
            "Gulp. Pardon me. Gulp.", "Small fish, big gesture.",
        ],
        plays: &[
            "Wheeee!", "I slid. On purpose.", "Snowball next time?", "Ten points for style.", "Belly first! It is the only way to travel!", "I kicked it with my better foot. They are the same foot.",
            "The ball rolled. I respected its decision.", "Goal! I am also the goalkeeper. It is complicated.", "I shall sit on it. It may hatch.", "A round thing on a flat thing. This is home.",
            "Catch! I have no hands. I see the problem.", "I dived for it. On land. Do not try that.",
        ],
        climbs: &[
            "One small step for a penguin. They are all small steps.", "We do not fly. We use equipment.", "A ladder. How very undignified. Hold my fish.", "Left foot. Other left foot.", "If my colony could see me now.",
            "I trust this ladder more than I trust my wings.",
        ],
        high: &[
            "So this is what flying is like. It is mostly standing.", "A fine ledge. I would raise a family here.", "The view is excellent. I can see the cold parts.",
            "I am a bird on a high place. It took a while, but here we are.", "Announcing from the balcony: honk.", "Do not look down. I looked down. It is fine. I am fine.",
            "From here I could slide all the way to the clock.", "A window seat. How civilised.",
        ],
    },
    Kind {
        food: Food { colour: 0xf08a30, art: ["......g.", "...##ggg", ".##oo#g.", "#ooso#..", "#sowo#..", ".####..."] },
        id: "rabbit", name: "Rabbit", art: &RABBIT, treat: "a carrot", sound: "Thump!", quick: 1.5,
        coats: &[("White", [0xf6f2ee, 0xd8ccc4, 0xffffff]), ("Brown", [0xa87a54, 0x7c5638, 0xf4e6d4]), ("Grey", [0x9a9eae, 0x74788a, 0xf2f2f6]), ("Black", [0x3c3846, 0x282430, 0xc8c2d0])],
        names: &["Hops", "Clover", "Flocke", "Pepper", "Button", "Emma"],
        says: &[
            "Hop, hop. That is how I scroll.", "I am all ears. Literally.", "Did you hear that? I did. I hear everything.", "I multiplied two numbers. They became forty.", "Carrots are good for the eyes. So is Night light.",
            "I dug a tunnel. It is one of the screen savers now.", "Quick! Super and an arrow puts a window aside.", "Never put all your files on one stick.", "I am late! No. The clock says I am not.", "Soft is strong.",
            "There is a meadow among the wallpapers. I tasted the flowers.", "My nose does that by itself.", "If something frightens you, hop away first and think then. Good for strange emails, too.",
            "I can turn my ears to two windows at once.", "Lettuce begin. That is a joke. A leafy one.", "Small steps. Big hops. Both count.", "I put a carrot into the To Do list. Twice.", "Shhh. The hedgehog sleeps.",
            "One, two, many. That is how rabbits count.", "A hat? No, thank you. Bad memories.", "I like the space between the windows. It is cosy.", "Spring is a feeling. You can have it in December.",
            "Twitch, twitch. All clear.", "Drink some water and stretch your ears. Your arms, I mean.", "I counted my feet. Four. All lucky.", "Thump, thump. That is morse for snack.",
            "I cleaned my ears. It took all morning. Worth it.", "I ran in a circle. It is the shortest way back to you.", "There is a hole in every garden. That is not damage. That is a door.",
            "My whiskers are as wide as I am. If they fit, I fit.", "I had a big idea. It hopped away. It will be back.", "The grass is greener at the top of the wallpaper.",
            "I nibbled a cable once. We do not nibble cables. I know that now.", "Everybody should have a burrow. Yours has a door with a password. Good.", "I froze. If I do not move, the meeting cannot see me.",
            "Dandelions are not weeds. They are lunch with a view.", "My ears heard your stomach. It said lunch.", "Hop first, land somewhere, call it a plan.",
            "I dug through three folders and found a photo from summer. Nice.", "Sometimes I jump for no reason. That is a very good reason.", "Do you know what is up? My ears. Always.",
            "It is only a shadow. It is only a shadow. It was only a shadow.", "A quiet morning is worth two loud afternoons.", "Shh. I am being a small cloud.",
            "I have a cousin with antlers. He tells everybody. Nobody believes him.", "I packed for a trip: clover, clover, a book about clover.",
            "I can sleep with my eyes open. You looked like that in the last video call.", "There is always one more tunnel.", "Two hops forward, one hop back. It is almost a dance.",
            "I sat so still that a butterfly saved me as a bookmark.", "Do not worry about the big hill. Look at the next tuft of grass.", "I am not nervous. I am very, very ready.",
            "Under the bed is a fine place. So is under the desk. Come and visit.", "The early rabbit gets the dew. The late one gets it from a bowl.", "My tail is a full stop. It ends every sentence nicely.",
            "I found a sock. It is a sleeping bag now.", "Leaf by leaf. That is how you eat a salad and how you write a book.", "The moon has a rabbit in it. Look closely tonight.",
            "Big ears, small mouth. More people should try it.", "You worked hard. You may have the crunchy part.",
        ],
        stroked: &[
            "So soft, I know.", "Between the ears. Yes.", "I flop over now. That is a compliment.", "My heart goes very fast. It always does.", "Gentle. Thank you.", "Chatter, chatter. That is my purring.",
            "Again, from nose to tail.", "You have quiet hands.", "I tucked my feet in. I am a loaf now.", "My nose slowed down. That means I am happy.", "Lower ear. The other lower ear.",
            "I put my chin on you. You belong to me now. It is official.", "Mmmf. Do not tell the fox.", "You stroke like a warm breeze.", "Oh. Oh! My foot is drumming.", "I could melt into the lawn.",
            "Flat rabbit. Very flat. Very happy.", "Once along the back. Then again. I will count. One. One. One.", "You are allowed in my burrow.", "I closed one eye. That is a lot of trust for a rabbit.",
        ],
        fed: &[
            "Crunch crunch crunch.", "Orange! My favourite flavour.", "The green end, too, please.", "I shall hide half of it. Do not look.", "Crunch. The whole house heard it.",
            "I started at the pointed end. There are rules.", "Carrots are a treat, not a dinner. But who is counting? You? Oh.", "I got orange on my nose. It stays there for later.", "Sweet, crisp and gone.",
            "You grew this? For me? With your own mouse?", "More greens tomorrow. Today: this. Exactly this.", "I thumped with joy. Sorry, neighbours.",
        ],
        plays: &[
            "Zoom!", "I jumped over it. Twice.", "Binky! That is what we call this.", "Catch me! You cannot.", "Over it! Under it! Around it!", "I nudged it with my nose. It is mine by law.",
            "Zig! Zag! You will never catch me!", "It rolled at me! I was brave for almost a second!", "A sideways jump! With a twist! Ten out of ten carrots!", "I raced the ball. The ball cheated.",
            "Again! My feet are still in the air!", "That is no carrot. I checked with my teeth.",
        ],
        climbs: &[
            "Is it safe? Is it steady? Is it high? Good, bad, good.", "Hop. Hop. Hop. Ladders are only very lazy stairs.", "Rabbits live under things. Today I try over things.",
            "Do not look at my feet. I am looking at my feet.", "Up the hole. A hole that goes up. How odd.", "My ears are there already. The rest will follow.",
        ],
        high: &[
            "I can hear all of the desktop from here!", "Two flat ears, one very wide view.", "It is a burrow without a roof. Or walls. Or a burrow.", "I shall just sit very, very close to the wall.",
            "The garden is smaller than I thought. And prettier.", "Nobody ever looks for a rabbit up here.", "If I thump, does the window shake? Let us not find out.", "Look, clover! No. That was a green button.",
        ],
    },
    Kind {
        food: Food { colour: 0x9a4ad0, art: ["...g....", "..ggg...", ".##.##..", "#wo#wo#.", "#oo#oo#.", ".##.##.."] },
        id: "fox", name: "Fox", art: &FOX, treat: "some berries", sound: "Yip!", quick: 1.25,
        coats: &[("Red", [0xe8702c, 0x4a2c24, 0xffffff]), ("Arctic", [0xf0f4f8, 0xb8c4d0, 0xffffff]), ("Silver", [0x70788a, 0x343846, 0xe4e8f0]), ("Sand", [0xe0b478, 0xa87c4a, 0xfff4e0])],
        names: &["Reineke", "Ember", "Rusty", "Saffron", "Finn", "Ruby"],
        says: &[
            "Psst. Right-click. That is where the clever things are.", "I know a shortcut. I know all of them: look in Help.", "The grapes were not sour. I simply had the wrong password.",
            "Trust, but look at the address first.", "Quick brown fox, at your service. The lazy dog is over there.", "Somebody asks for your password in an email? Ha. Amateurs.",
            "I went through the trash. Very interesting.", "Good things hide in More settings. I have hidden there myself.", "I never take the straight way. It is boring.", "The moon is out. Time for the best ideas.",
            "What does the fox say? It says: make a backup.", "I sorted your icons. In my head. They looked wonderful.", "I heard the ducks have a secret. I will find out.", "A clever plan needs a sticky note.",
            "Four words make a better password than one odd one.", "I was never here.", "My tail is my blanket. What is your excuse?", "Shh. Listen. Nothing. Beautiful.",
            "Type what you want into Programs. It understands more than it looks.", "Chess? I open with the fox gambit.", "Orange is not a colour. It is an attitude.", "I am not up to anything. Why do you ask?",
            "The forest wallpaper has a door. Keep looking.", "Two windows, side by side: drag one to each edge. You are welcome.", "I took the back door. There is always a back door. You should close yours.",
            "Rule one: never be where they look. Rule two: be somewhere cosy.", "I know what is in the biggest present. I will not say.", "A fence is a suggestion. I read it, and then I go round.",
            "Somebody left a chicken in the clip art. I noticed.", "I am not hiding. I am resting in a place that nobody knows.", "A shortcut is only long if you do not know it.",
            "I wrote you a note in invisible ink. It says hello.", "My footprints lead away from here. On purpose.", "Read the small print. The small print reads you.", "Do you hear that? Me neither. That is suspicious.",
            "Never brag about the den. Never post a photo of the den.", "A red coat is no disguise. It is confidence.", "Half of being clever is waiting. The other half is snacks.",
            "Ask me anything. I will answer something else.", "I traded a feather for a button and the button for a better feather.", "The dog and I are related. We do not bring it up at dinner.",
            "Dusk is my morning coffee.", "I tried honesty today. It works. Who knew?", "There are nine ways out of this room. You only use one.", "Yes, it is a trick. It is a good one, though.",
            "I solved the Sudoku. I also ate the pencil.", "If it sounds too good to be true, sniff it again.", "I borrowed your idea. I will bring it back improved.", "The moon owes me a favour.",
            "Nothing is lost. Some things are only well hidden. By me.", "People say sly. I prefer well prepared.", "I made a map of your desktop. X marks the nap.", "When everybody runs left, look right.",
            "I listened at the wall. The neighbours are watching a film about foxes.", "A little mischief keeps the fur shiny.", "I never lie. I leave out the dull parts.",
            "You save your work twice? I like the way you think.", "I was the quick one in that sentence with all the letters.", "The snow tells you who was here. So does the browser history.",
            "I had a plan B. Then I had a berry. The berry won.",
        ],
        stroked: &[
            "You found the good spot. Clever.", "Mind the tail. It is precious.", "I allow this. Tell nobody.", "Heh. That tickles.", "Hmm. We could be friends.", "Yip.", "My fur is winter quality, you know.",
            "I trust you a little more now.", "Careful. You could get used to this. So could I.", "Behind the left ear is a button that turns off the clever part.", "I meant to steal something. I forgot what.",
            "That noise was not a purr. You cannot prove it was.", "I am being tamed. How embarrassing. Carry on.", "One hand for me, one eye on the door. Good.", "Your sleeve is orange now. It suits you.",
            "I know a dozen tricks and this is better than all of them.", "My brush is fluffed up twice its size. Look at that.", "If you tell the badger, I shall deny it.",
            "Hm. You are not on my list any more. The good list, I mean. You are on it.", "Curl, tail, nose. Do not wake me.",
        ],
        fed: &[
            "Berries! How did you know?", "I would have found them anyway.", "One for now, one for the hiding place.", "You are cleverer than you look.", "Sweet, and nobody chased me for it. A new feeling.",
            "I had my eye on those since morning.", "Blue tongue? What blue tongue?", "I would have paid with a secret.", "A snack that comes to me. I must be getting old. Or loved.",
            "Leave the basket here and look away for a moment.", "These are not sour. I take back what I said.", "Three for me, none for the evidence.",
        ],
        plays: &[
            "Too slow!", "I was behind you all the time.", "A feint! And a jump!", "I hid the ball. Good luck.", "You looked at my face. You should have looked at my feet.", "Mousing leap! High up, nose down, perfect!",
            "I let the ball think that it was winning.", "It went left. I was already left.", "I could return it. What is it worth to you?", "Three balls. No, one. I am simply that quick.", "Ha! Through the legs!",
            "And now you see it, and now you do not.",
        ],
        climbs: &[
            "A ladder. I happened to have one on me.", "Nobody ever looks up. That is where the good things are.", "Quiet on the rungs. Skip the third one, it creaks.", "I am only borrowing this wall.",
            "Higher ground. Page one of the handbook.", "If anybody asks, I was always up there.",
        ],
        high: &[
            "From here I see every way in and every way out.", "Not a sound. I am part of the title bar now.", "A henhouse would look good right about there.", "The best hiding place is in plain sight, slightly above.",
            "I can read the whole window upside down. Interesting.", "Lord of the ledge. Duke of the title bar.", "You close this window, and I land on my feet. We both know that.",
            "A rooftop at dusk. All I need is a saxophone.",
        ],
    },
    Kind {
        food: Food { colour: 0x7cc850, art: ["........", "...##...", "..#wo#..", ".######.", "#wo##wo#", ".##..##."] },
        id: "duck", name: "Duck", art: &DUCK, treat: "some peas", sound: "Quack!", quick: 0.9,
        coats: &[("Yellow", [0xf5cf42, 0xd8a628, 0xfff4c0]), ("White", [0xf8f8f4, 0xd0d4d8, 0xffffff]), ("Brown", [0xa88058, 0x7a5a3c, 0xe8d4b8]), ("Blue", [0x6aa8e0, 0x4680b8, 0xe8f4ff])],
        names: &["Quax", "Daphne", "Puddle", "Erna", "Sir Quack", "Lotte"],
        says: &[
            "Quack.", "Tell me your problem, slowly, from the beginning. … There, you see? You found it yourself.", "Calm on top, paddling below. Like you.", "Water off my back. Try it with rude emails.",
            "I looked at Under water. Much too wet.", "Rain! At last! Look at Weather.", "Get your ducks in a row: a folder for each.", "I float, therefore I am.", "Is there a pond in Settings? There ought to be.",
            "Bread is bad for ducks. Cookies are bad for browsers. Think about it.", "I put everything on one bill. That is a joke about money.", "Follow me! I do not know where to, but follow me.",
            "It is only a bug if it does not taste good.", "Quack means many things. This one means: well done.", "I sat on a file for three weeks. Nothing hatched.", "One leg, then the other leg. That is the whole secret.",
            "I dive. I come up. Something is different. It is the clock.", "The desktop cat looks at me strangely.", "Do not duck the question. Ask Help.", "If it looks like a button, click it.",
            "The best ideas come in the bath.", "My feathers are waterproof. Your keyboard is not. Careful with the tea.", "Quack quack. Sorry, that was private.", "V is for flying south. Ctrl+V is for paste.",
            "I paddled across the screen. My feet want you to know that.", "Quack is the same forwards and in the rain.", "Explain it to me again, but as if I were a duck.", "I shook my tail. That was the whole meeting.",
            "My umbrella is built in.", "There is a puddle in every day. Jump in or walk around, but notice it.", "I followed a boat once. It was a leaf. We had a good time.",
            "Breadcrumbs are for finding the way home. And for websites.", "I waddle on land, I glide on water. Everybody has a place where they glide.", "The pond was closed today. I complained to a frog.",
            "Did you turn it off and on again? I did that with my head under water.", "I quacked at the echo. The echo was very polite.", "A bath, a nap, a snack. I call it project management.",
            "Ducklings walk in a line. That is the first spreadsheet.", "Ripples! I made ripples! Those are mine!", "If you are stuck, float for a while.", "Somebody said duck, and everybody bent down. Rude.",
            "I lost a feather. If you find it, write something nice with it.", "It is raining somewhere. I am happy for them.", "My left foot says go. My right foot says also go. Good team.",
            "A swan is just a duck with a marketing department.", "I tried to whisper. Quack. See?", "You have eleven tabs open. That is a lot of ponds.", "Upside down, tail up: that is how I search for things.",
            "Good weather for me is bad weather for your hat.", "I have no pockets. Everything I own is a feeling.", "Say it out loud. That is what I am here for.",
            "A little oil on the feathers, and the day runs right off.", "I saw my reflection. We nodded.", "Why run when you can be carried by the river?", "The reeds told me a rumour. It was mostly wind.",
            "I hatched on a Tuesday. It has been going well since.", "You missed a semicolon. Just a feeling. I say that to everybody.", "Night on the pond is quiet. The stars are in it twice.",
            "I took the lead. Then I took the bread. Then I took a nap.", "Every egg was a deadline once.",
        ],
        stroked: &[
            "Quack quack quack!", "Against the feathers? With them, please.", "That deserves a wiggle.", "Fluffy, am I not?", "I shall float on that all day.", "Wiggle wiggle.", "You have good hands for a goose.",
            "Hm-quack.", "Oooh, down the neck. Quaaaack.", "My tail did that on its own.", "You smoothed a feather that has bothered me since spring.", "I puffed up. Now I am a large duck.",
            "A happy little shake. Watch your screen. Drops.", "Is this what bread feels like?", "Quack, softly. That is my inside quack.", "I nibbled your finger. In duck, that is a poem.",
            "Both wings, please. Symmetry matters.", "I would swim upstream for this.", "Eyes closed. Bill tucked in. Perfect.", "More of that and I shall lay something.",
        ],
        fed: &[
            "Peas! Quack!", "Gobble gobble.", "You know what ducks like. Respect.", "Are there more in the pond?", "Pea by pea by pea by pea.", "One rolled away! After it!",
            "Better than bread. And better for me. You read up on it!", "I dabbled. It was delicious.", "Fast hands, faster bill.", "Those were round. I approve of round.",
            "Green on the outside, green on the inside, quack all over.", "I counted nine peas. Now I count none.",
        ],
        plays: &[
            "Splash!", "It floats! I float! Everything floats!", "I caught it with my beak.", "Quack-tastic.", "It bobbed! I bobbed! We bobbed!", "I steer with my feet. Mostly.", "Quack and pass! Quack and pass!",
            "I was aiming for the pond.", "Wing trick! Did not work! Still a wing trick!", "That ball has never been wet. We should change that.", "A dive, a splash, a save!", "I chased it, then it chased me. Fair is fair.",
        ],
        climbs: &[
            "I have wings, but I also have a ladder.", "Webbed feet and thin rungs. This will be fun.", "Slap. Slap. Slap. Do you hear my feet?", "Going up! Quack for the third floor!", "The way to a higher pond.",
            "A row of rungs. All in a row. I like it.",
        ],
        high: &[
            "Is this a diving board? It looks like a diving board.", "Low clouds today. Hello, clouds.", "From up here the desktop looks like a very purple lake.", "I am a duck on a roof. The weather can come now.",
            "Quack! It carries so much further up here!", "All these windows, and not one bird bath.", "I shall sit here and look at the horizon in a meaningful way.",
            "When I am ready, I will glide down. Or flop. We shall see.",
        ],
    },
    Kind {
        food: Food { colour: 0xe0454a, art: ["...bgg..", ".##b##..", "#oowoo#.", "#ooooo#.", "#ooooo#.", ".#####.."] },
        id: "hedgehog", name: "Hedgehog", art: &HEDGEHOG, treat: "an apple", sound: "Snuffle.", quick: 0.6,
        coats: &[("Brown", [0xf0d8b0, 0x7a5638, 0xfff4e0]), ("Blond", [0xfff0dc, 0xc8a070, 0xffffff]), ("Dark", [0xd8c0a0, 0x453830, 0xf0e4d4]), ("Autumn", [0xf4d0a8, 0xa84c28, 0xfff0dc])],
        names: &["Iggy", "Mecki", "Spike", "Nettle", "Thistle", "Bodo"],
        says: &[
            "I am prickly outside and nice inside.", "Snuffle, snuffle. Something smells of new files.", "When it is all too much, roll up for a minute. Breathe helps.", "Slowly. There is no hurry on this desktop.",
            "I sleep all winter. Your computer may, too: shut it down at night.", "A leaf stuck to me. I call it a sticky note.", "Good fences, good passwords.",
            "I walked all the way across the screen. It took a while. It was nice.", "Nobody ever stole anything from a hedgehog.", "It is evening. My morning. Good morning!",
            "Do not touch strange attachments. I do not either.", "I have six thousand spines and not one of them points at you.", "There is a quiet place behind the windows.", "Small and careful, that is how one gets old.",
            "Mushrooms? No. Icons.", "I read the whole Help. Chapter one is my favourite.", "Ball? I am one, if necessary.", "I collected some apples. The fruit. Only the fruit.", "Every path begins with a snuffle.",
            "Do not disturb is a setting. I love that setting.", "The night light is on. It is like dusk. Perfect.", "One thing after the other. Then a nap.",
            "If you are lost, go back to where the hedge was. Super+D shows the desktop.", "Shy? Me? … Hello.", "I rolled up. I unrolled. Still here. That went well.", "The moon is up. My shift begins.",
            "I have small legs and long evenings.", "A pile of leaves is a palace with no rent.", "Slow is only fast with more looking.", "Snuff, snuff. Somebody had toast.",
            "I went to the end of the garden once. I brought back a story and a snail.", "I do not hug often, but when I do, people remember it.", "Please check the bonfire before you light it. I might be in there.",
            "It rained. The worms came up. A very good programme tonight.", "My winter plan is ready: eat, leaf, sleep.", "A saucer of water is nicer than milk. Just so you know.",
            "I like people who walk softly and close doors gently.", "Everything has a soft side. You have to wait for it.", "There was a loud noise. I became a ball. It was the start-up sound.",
            "I tidied my spines. All of them. Ask me how my evening was.", "Six o'clock is dawn, whatever the clock says.", "I would like a hole in that fence, about this big. Thank you.",
            "Shoes. Shoes everywhere. Then: a cosy one.", "A lamp in the window, and somebody typing. That is a nice garden.", "I met a cactus. We understood each other at once.",
            "You can be spiky today. I shall sit with you anyway.", "Moths are the late show.", "I forgot what I was looking for, but I found a nice spot.", "The path is made of small dark steps and one warm light.",
            "I snore. The leaves shake. It is called ambience.", "Nobody expects anything of you after midnight. Try it.", "I put an apple on my back once, for a photo. I am not proud of it.",
            "Close a window when there is a draught. Any window.", "A little rustle here, a little rustle there, and the day is done.", "Tonight I walk to the left edge. Do not wait up.",
            "Being small means that everything is an adventure.", "I knocked on the flower pot. Nobody was in. I am in now.", "Hiding is fine. Coming out again is finer.",
            "My autobiography is called Under The Hedge. It is short.", "It is all right to need a nest.",
        ],
        stroked: &[
            "With the spines, please, not against them.", "I unrolled for you. That is rare.", "Snuffle. That means thank you.", "Careful. Good. Very good.", "My belly is soft. That is a secret.", "Nobody ever does that.",
            "Hmmmm.", "You are braver than most.", "You waited until my spines lay flat. That was polite.", "Oh. The forehead. Yes. That is the place.", "I am a brush, but a grateful one.",
            "Snff. Something in my eye. A spine, surely.", "Small circles, please. Clockwise.", "I only curl up half way for you.", "That was brave of us both.", "My nose is wet. That means all is well.",
            "Tickles. Tickles. Do not stop.", "I have never been a lap hedgehog before.", "Ouch? No? Good. Go on.", "You can put your hand there until spring.",
        ],
        fed: &[
            "An apple! A whole one!", "Crunch. Snuffle. Crunch.", "I shall carry the rest home on my back.", "Very kind. Very crunchy.", "Apple juice on my nose. That will keep me busy.", "I heard myself chew. Marvellous.",
            "The core as well. I waste nothing.", "Slowly, slowly, all gone.", "This will do me until the leaves fall.", "A picnic! At night! With you!", "Snuffle means please. Snuffle snuffle means more.",
            "Round food for a round animal.",
        ],
        plays: &[
            "I roll! Look!", "Whoops, I pricked the ball.", "Round and round.", "That was fast. For me.", "I am the ball now. No, that one is the ball. I am confused.", "I bumped it. Very gently. It went quite far.",
            "Pushed it with my nose. That is my whole technique.", "Wait, let me catch my breath. And the ball.", "Two round things rolling. Poetry.", "It stuck to me! I am a hat stand!",
            "I hurried! I really hurried! Did it look like it?", "Half a metre! A new personal best!",
        ],
        climbs: &[
            "Hedgehogs climb better than you think. Nobody ever asks.", "One rung. Rest. One rung. Rest.", "If I fall, I bounce. Probably.", "A little higher than the hedge today.", "Tiny steps, tiny claws, tiny gasp.",
            "Is there a leaf pile up there? I shall find out by midnight.",
        ],
        high: &[
            "I am above the hedge. I shall need a new name.", "The lights are pretty from up here.", "I made it. Give me a moment. Snuffle.", "Nobody can step on me here. How restful.", "So this is where the birds do it.",
            "I rolled up. Now I am a very small roof ornament.", "May I stay? It is quiet, and the title is nice.", "I see my nest from here. It looks tidy. It is not.",
        ],
    },
    Kind {
        food: Food { colour: 0x7cc850, art: ["....####", "..##ooo#", ".#ooswo#", "#oosoo#.", "#osoo#..", "b####..."] },
        id: "turtle", name: "Turtle", art: &TURTLE, treat: "a leaf", sound: "…", quick: 0.35,
        coats: &[("Green", [0x8fcf4a, 0x3f8a3c, 0xd0dc8c]), ("Sea blue", [0x5ac0d0, 0x2c7a94, 0xc4e4d8]), ("Brown", [0xc8a060, 0x7c5a34, 0xe4d4a8]), ("Coral", [0xf08a78, 0xb04c50, 0xf8dcc0])],
        names: &["Schildi", "Tortuga", "Shelly", "Gustav", "Oma", "Moss"],
        says: &[
            "Hello. … I began to say that yesterday.", "I am one hundred and four. In my day we had one window.", "I carry my house with me. You have a USB stick.", "The hare is faster. The hare is also asleep.",
            "Take your time. The computer waits. That is what it is for.", "I remember every file. Slowly.", "Do it once and do it right. And then save it.", "Oh, the clock changed again.",
            "I started crossing the screen at breakfast.", "Patience is a program that runs in the background.", "Nothing is urgent. Some things are only loud.", "An old shell learns new tricks. Slowly.",
            "I have seen many updates. This one is good.", "It gets easier. Everything does.", "I withdraw into my shell now and then. The Terminal is one, too.", "Eat your greens.",
            "There is a beach among the wallpapers. I was born there.", "Look twice, click once.", "The sea is patient. The sun comes up. So does the desktop.", "You did more today than you think.",
            "I once raced a progress bar. It was very exciting.", "Rest is also work.", "When I was young, a megabyte was a lot.", "Write it down in the Journal. In fifty years you will be glad.",
            "I was going to say something at noon. … Which noon?", "Walls? I am wearing mine.", "The snail overtook me. We wave to each other.", "I have been thinking. … I shall let you know.",
            "Fast food is a lettuce that rolls downhill.", "Somebody called me old. That was in nineteen twenty.", "Every long way is made of here.", "The tide comes. The tide goes. I sit in between.",
            "I blinked, and it was autumn.", "Your computer started in thirty seconds. What did you do with all that time?", "I put my head in. It was dark. I liked it. I put my head out. You are here. I like that, too.",
            "A stone is a good listener. I learned from the best.", "Do not hurry a flower. Do not hurry a download.", "I had a watch once. It got tired.", "In a hundred years nobody will ask how many emails you answered.",
            "I met a tortoise. We argued about who is who. It took all summer.", "Wrinkles are the maps of good naps.", "Left foot. … Right foot. … You see, it works.",
            "Everything I own I can carry. Everything I need is under this lamp.", "There is no such thing as late. There is only later.", "Sunshine on the shell. I would write it down, but it is still going on.",
            "I am not slow. I am thorough.", "The deeper the water, the quieter the fish.", "A small step is a step. I looked it up.", "I saw the first desktop. It was a rock. It never crashed.",
            "When they push, I pull my head in. When they smile, I put it out.", "One lettuce leaf, chewed well, is a banquet.", "I had a great idea in spring. It should arrive about now.",
            "Sit a while. The chair will not mind.", "I forgot my age. It was a large round number.", "Today I turned round. It was a full day.", "The moon pulls the sea. Nobody pulls me.",
            "You are doing fine. I have watched for a long time and I can tell.", "If the road is long, bring a nice shell.", "Undo is a fine thing. We did not have that on the beach.",
            "Good evening. … It was morning when I started that sentence.",
        ],
        stroked: &[
            "Oh. … That is nice.", "On the shell I feel it a minute later. … There it is.", "Thank you, young one.", "A little further back. No hurry.", "Mmmmmm.", "I shall remember this for eighty years.",
            "My shell shines now.", "You have patience. I like that.", "Ah. … Yes. … The third plate from the left.", "I felt that. It has just arrived.", "You may lean on me. Many have.",
            "A polish! I was due for one in nineteen eighty.", "My neck came out by itself. How about that.", "Hmmmm. … Hmmmm. … That was one Hmmmm.", "Warm hand, warm stone. The same thing, almost.",
            "Stay as long as you like. I will.", "I am smiling. You can see it by next week.", "There is moss on that side. I am fond of it.", "Under the chin. … A little more. … There goes the afternoon.",
            "That was the best minute of the decade.",
        ],
        fed: &[
            "A leaf. … Excellent. … Leaf.", "I shall eat it by Thursday.", "Crisp. As in the old days.", "Thank you. I will save half.", "Chew. … Chew. … Chew. … Is it still today?",
            "It has a stem. A stem is a second course.", "Salad. The answer to most things.", "I shall begin at the edge and see where life takes me.", "You brought it all the way here? At that speed?",
            "Fresh dew on it. You think of everything.", "One bite now. One bite after the weekend.", "Green. My favourite temperature.",
        ],
        plays: &[
            "Wait. … Wait. … Got it!", "That was wild.", "I am out of breath. Give me a week.", "Did you see? I ran!", "I saw it go by. Beautiful.", "Give it a moment. It will come back round.",
            "I am running. This is what it looks like.", "Touched it! … Yesterday, I think.", "Let it come to me. Let everything come to me.", "I blocked it. With the house.", "A sprint! A whole foot of it!",
            "One more round? See you on Thursday.",
        ],
        climbs: &[
            "Rung one. … We shall speak again at rung two.", "I bring my house up with me. It saves going back.", "A turtle on a ladder. I waited a century to try this.", "Patience has four legs and a handrail.",
            "Up I go. … Up I went. … Up I am going.", "Tell the others I have gone upstairs.",
        ],
        high: &[
            "I have arrived. Has anything happened since?", "A good view. I shall look at all of it. One bit a day.", "Somebody must have helped me up here. It was me.",
            "High up, and still at home. That is the good thing about shells.", "I can see my egg from here. Sentimental.", "No need to rush down. No need to rush at all.", "The sun reaches me first up here. … There it is.",
            "If the window moves, I move. We have an understanding.",
        ],
    },
];

/// What all of them know: things about the computer.
const TIPS: &[&str] = &[
    "Press the logo key and just type what you want.", "Drag a window to the edge and it fills half the screen.", "Lost something? Ctrl+Space finds it.", "Thrown away by mistake? The trash gives it back.",
    "F1 opens the help, wherever you are.", "You can have a sticky note: right-click the desktop.", "Tired eyes? Try Night light, near the clock.", "There are more programs in Get Programs. All free.",
    "Type 12*7 into Programs. It can count.", "The Print key takes a picture of the screen.", "Click the clock and you see the whole month.", "Logo and D shows the desktop, and hides it again.",
    "To Do remembers what you need from the shop.", "Your own photo can be the wallpaper: open it and press As wallpaper.", "The key F2 gives a file another name.", "Logo and L locks the screen when you go away.",
    "The dock can be at any side. Look into Settings, Dock.", "Alt+Tab goes from window to window.", "Double-click a window's title to make it large.", "The screen savers are in 3D. Try the aquarium.",
    "Piano shows you which keys to press.", "A backup today saves tears tomorrow.", "Something is too small? Settings, Desktop and text size.", "Wallpapers can change by themselves, every day.",
    "The four little squares near the clock are four desktops, one for work, one for play.", "A right click on nearly anything shows what you can do with it.",
    "Say how large the text should be in Settings. Your eyes will thank you.", "The World Clock knows what time it is for your friends far away.", "Flashcards ask you again what you got wrong.",
    "Do not disturb keeps the notes quiet while you concentrate.", "The Journal keeps a page for every day, and a face for how it was.", "You can draw your own picture for the lock screen, pixel by pixel.",
    "Every look can have another accent colour. Try yours.", "The Converter turns cups into litres and miles into kilometres.", "Breathe is one quiet minute. You have one quiet minute.",
    "Drag a window's edge to make it the size you want.", "Sticky notes stay where you put them, even after a restart.", "Pictures has a full screen, for showing off.",
    "Help understands your own words. Just type what you are looking for.", "Pets climb onto windows. Drag the window, and they come along.",
];

/// When what they stood on is gone.
const FELL: &[&str] = &[
    "Oof. Who moved the floor?", "I meant to do that.", "Did anybody see that? Good.", "Down is quicker than up. Noted.", "A soft landing. For the ground.", "Hey! I was sitting there!", "And that is gravity.",
    "Whoops-a-daisy.", "Next time, a warning, please.", "I am fine. My pride is over there.",
];
/// When they should climb and cannot.
const NOWHERE: &[&str] = &[
    "There is nothing up there to climb on. Open a window!", "A ladder needs something to lean on. Have you got a window?", "I would, but where to? Leave me some room next to a window.",
];
/// On the way down again.
const DOWN: &[&str] = &[
    "Coming down!", "That was nice. Back to the ground.", "Enough fresh air for now.", "Make way below!",
];

/// Something that fits the hour or the day.
fn of_the_hour() -> &'static [&'static str] {
    let t = sys::now();
    match (t.month, t.day, t.weekday, t.hour) {
        (11, 24..=26, ..) => &[
            "Merry Christmas! I got you a wiggle.", "I ate a bit of the tinsel. Sorry.", "Is that present for me? It is the right size.", "The tree is a ladder with lights. I tested it.",
            "I wrapped a present for you. It is a nap. Unwrap it later.", "Snow or no snow, it is cosy here.",
        ],
        (11, 31, ..) | (0, 1, ..) => &[
            "Happy New Year!", "New year, same good friend.", "Fireworks are fine on the screen. Outside they are too loud.", "I made a resolution: more snacks.",
            "This year is still quite empty. Let us put something nice in it.",
        ],
        (9, 31, ..) => &[
            "Boo!", "I am going as a bigger one of me.", "Something rustled in the trash.", "Trick or treat? I choose treat. I always choose treat.", "I saw a ghost. It was a white window.",
        ],
        (_, _, 5, 12..) => &[
            "Friday! Nearly there.", "The weekend is so close I can smell it.", "One more hop, and it is weekend.", "Whatever is not done by now likes Mondays anyway.",
        ],
        (_, _, 0 | 6, _) => &[
            "It is the weekend. Do something nice.", "No alarm clock today? Good.", "Weekend rules: slow breakfast, long walk, no alarm.", "The computer has time today. You should, too.",
            "You could draw something today. I would sit for a portrait.",
        ],
        (_, _, _, 5..=8) => &[
            "Good morning! Did you sleep well?", "So early! I admire that.", "The day is still in its wrapping paper.", "First a drink, then the email. In that order.",
        ],
        (_, _, _, 12..=13) => &[
            "Lunch? Lunch.", "Have you eaten something?", "Half the day is done. Well done, half of you.", "A break is also something you can finish.",
        ],
        (_, _, _, 22..=23 | 0..=4) => &[
            "It is late. Go to bed soon.", "Even the wallpaper is yawning.", "Tomorrow is another day. Save, and sleep.", "The stars came out, and you are still here.", "Whatever it is, it looks smaller tomorrow.",
            "Shhh. The icons are asleep.",
        ],
        _ => &[
            "How is it going?", "I like it when you are here.", "You are good company.", "Just checking on you. Carry on.", "I was about to ask you the same thing.", "Nice to see you. I see you a lot. It stays nice.",
            "Sit up straight. I will if you will.", "Look at something far away for a moment. That is good for the eyes.",
        ],
    }
}

/// Frame 0 stands, 1 and 2 walk, 3 sleeps, 4 blinks, 5 bites.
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
                b'e' if frame == 3 || frame == 4 => mix(o, 0x2a1d2e, 170),
                b'e' => 0x16121c,
                b'p' => 0xe8798f,
                b'y' => 0xf5a030,
                _ => continue,
            };
            let i = if right { i as i32 } else { 15 - i as i32 };
            // (biting, the front of it is a little lower)
            let low = (frame == 5 && j < 10 && (i >= 8) == right) as i32;
            c.fill(Rect::new(x + i * n, y + (j as i32 + low) * n, n, n), p);
        }
    }
}

// --- what they can stand on ----------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum On {
    Ground,
    /// The upper edge of a window; without room over it, its title bar.
    Window(u32),
    /// The free place in the dock.
    Dock,
}

/// The screen, as an animal sees it.
#[derive(Clone, Default, PartialEq)]
pub struct World {
    /// The desktop without the dock.
    pub a: Rect,
    /// The windows that can be seen, the topmost last.
    pub windows: Vec<(u32, Rect)>,
    pub dock: Option<Rect>,
    /// One window lies over everything.
    pub covered: bool,
}

/// A place to stand: how high the feet are, from where to where, and how
/// large somebody can be there.
struct Perch {
    y: i32,
    x0: i32,
    x1: i32,
    size: i32,
}

impl Perch {
    /// How far the middle of the animal can go.
    fn span(&self) -> f32 {
        (self.x1 - self.x0 - 16 * self.size).max(1) as f32
    }
    fn middle(&self, x: f32) -> f32 {
        (self.x0 + 8 * self.size) as f32 + self.span() * x
    }
    fn part(&self, middle: f32) -> f32 {
        ((middle - (self.x0 + 8 * self.size) as f32) / self.span()).clamp(0.0, 1.0)
    }
}

impl World {
    fn perch(&self, on: On, size: i32) -> Option<Perch> {
        let a = self.a;
        let p = match on {
            On::Ground => return Some(Perch { y: a.bottom() - 2, x0: a.x + 10, x1: a.right() - 10, size }),
            On::Window(id) => {
                let r = self.windows.iter().find(|w| w.0 == id)?.1;
                let over = r.y - 12 * size >= a.y;
                // (in the title bar it leaves the buttons free)
                let (y, x1) = if over { (r.y + 1, r.right()) } else { (r.y + TITLE_H, r.right() - 96) };
                Perch { y, x0: r.x.max(a.x), x1: x1.min(a.right()), size: size.min((y - a.y) / 12) }
            }
            On::Dock => {
                let d = self.dock?;
                Perch { y: d.bottom() - 1, x0: d.x, x1: d.right(), size: size.min(d.w / 16).min(d.h / 12) }
            }
        };
        (p.size >= 2 && p.x1 - p.x0 >= 16 * p.size && (on == On::Dock || p.y < a.bottom() - 30)).then_some(p)
    }
}

/// How to get from one place to another.
#[derive(Clone, Debug)]
struct Plan {
    to: On,
    /// Where it begins (the middle of the animal).
    foot: f32,
    /// A ladder there: its middle, its upper and its lower end. None: it jumps.
    ladder: Option<(i32, i32, i32)>,
    up: bool,
    jump: (f32, f32),
}

struct Ladder {
    x: i32,
    top: i32,
    bottom: i32,
    /// How much of it is there.
    shown: i32,
    up: bool,
    leaving: bool,
    between: [On; 2],
    next: Instant,
}

impl Ladder {
    fn high(&self) -> i32 {
        self.bottom - self.top
    }
    fn step(&self) -> i32 {
        (self.high() / 16).max(14)
    }
    /// It is put up from where the animal stands, and drawn in after it.
    fn part(&self, w: i32) -> Rect {
        let y = if self.up == self.leaving { self.top } else { self.bottom - self.shown };
        Rect::new(self.x - w / 2, y, w, self.shown)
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
    /// Food falls down in front of it, and it eats.
    Eat,
    /// To the foot of a ladder (or to the edge), putting it up, on it.
    Go,
    Build,
    Climb,
    Fall,
}
/// An animal of somebody else's.
pub struct Guest {
    pub visit: String,
    pub from: String,
    pub who: String,
    /// What it brought, until it is taken.
    pub file: Option<std::path::PathBuf>,
    pub until: Instant,
    pub strokes: i64,
    pub treats: i64,
}
pub struct Pet {
    pub guest: Option<Guest>,
    /// It is visiting somebody: which visit, since when.
    pub out: Option<(String, Instant)>,
    /// On its way to the edge of the screen, and over it.
    leaving: bool,
    pub gone: bool,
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
    climbs: bool,
    world: World,
    on: On,
    /// Where on that, 0 to 1; and in pixels: its middle, its feet, its size there.
    x: f32,
    at: (f32, f32),
    n: i32,
    plan: Option<Plan>,
    ladder: Option<Ladder>,
    /// While it falls: how fast, from where, and what it does not land on.
    speed: (f32, f32),
    from: (f32, Option<On>),
    dropped: bool,
    right: bool,
    mood: Mood,
    until: Instant,
    next: Instant,
    step: usize,
    says: Option<(Vec<String>, Instant)>,
    speak_at: Instant,
    last: Vec<&'static str>,
    ball: f32,
    /// How far it is with its meal.
    meal: i32,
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

/// Steps until the food is on the ground, and bites (of two steps) until it is gone.
const FALLS: i32 = 7;
const BITES: i32 = 4;

/// One's own (first) animal, for a journey.
pub fn traveller(s: &Settings) -> Option<crate::visit::Traveller> {
    let p = of(s).into_iter().next()?;
    Some(crate::visit::Traveller { kind: p.kind.id.into(), coat: p.coat, name: p.name, size: p.size })
}

/// What it said lately is not said again so soon.
const REMEMBERS: usize = 40;

impl Pet {
    fn new(kind: &'static Kind, coat: usize, name: String, s: &Settings, i: usize) -> Pet {
        let now = Instant::now();
        let size = s.int("pet_size", 4).clamp(2, 6);
        let mut p = Pet {
            guest: None, out: None, leaving: false, gone: false,
            kind, coat, name, size, temper: s.int("pet_temper", 1).clamp(0, 2) as usize, talks: s.int("pet_talk", 1).clamp(0, 2) as usize, follows: s.int("pet_follow", 0) == 1, sounds: s.int("pet_sound", 0) == 1, climbs: s.int("pet_climb", 1) == 1,
            world: World::default(), on: On::Ground, x: [0.55, 0.25, 0.8][i % 3], at: (0.0, 0.0), n: size, plan: None, ladder: None, speed: (0.0, 0.0), from: (0.0, None), dropped: false,
            right: i == 1, mood: Mood::Sit, until: now + Duration::from_secs(4 + 2 * i as u64), next: now, step: 0, says: None, speak_at: now, last: vec![], ball: 0.5, meal: 0, strokes: 0, dice: Dice::new(),
        };
        p.speak_later();
        p
    }
    /// Somebody else's animal comes in at the edge.
    pub fn guest(t: &crate::visit::Traveller, s: &Settings, g: Guest) -> Option<Pet> {
        let kind = KINDS.iter().find(|k| k.id == t.kind)?;
        let mut p = Pet::new(kind, t.coat, t.name.clone(), s, 1);
        (p.size, p.n, p.guest) = (t.size.clamp(2, 6), t.size.clamp(2, 6), Some(g));
        p.enter();
        Some(p)
    }
    fn enter(&mut self) {
        let left = self.dice.roll(2) == 0;
        (self.on, self.x, self.right) = (On::Ground, if left { 0.0 } else { 1.0 }, left);
        (self.leaving, self.gone, self.plan, self.ladder) = (false, false, None, None);
        self.mood(Mood::Walk, 7);
    }
    /// To the edge of the screen and away (on this visit, or home).
    pub fn leave(&mut self, visit: Option<String>) {
        if let Some(v) = visit {
            self.out = Some((v, Instant::now()));
        }
        if !self.leaving {
            self.leaving = true;
            self.right = self.x > 0.5;
        }
    }
    pub fn come_home(&mut self) {
        self.out = None;
        self.enter();
    }
    /// Its name; a guest also says where it lives.
    fn called(&self) -> String {
        self.guest.as_ref().map_or(self.name.clone(), |g| format!("{}, {}'s", self.name, g.who))
    }
    /// Words of its own.
    pub fn tell(&mut self, t: &str) {
        let words = t.split(' ').count() as u64;
        self.says = Some((wrap(t, 240), Instant::now() + Duration::from_millis(5000 + 400 * words)));
        self.speak_later();
    }
    /// Where it puts its foot down, when it walks on the ground.
    pub fn treads(&self) -> Option<i32> {
        (self.on == On::Ground && !self.gone && matches!(self.mood, Mood::Walk | Mood::Go | Mood::Play)).then_some(self.at.0 as i32)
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
        if self.last.len() > REMEMBERS {
            self.last.remove(0);
        }
        let words = t.split(' ').count() as u64;
        self.says = Some((wrap(t, 240), Instant::now() + Duration::from_millis(3200 + 330 * words)));
        self.speak_later();
    }
    /// Something about its life, or about where it is.
    fn chat(&mut self) {
        let k = self.kind;
        let from = if self.on != On::Ground && self.dice.roll(2) == 0 { k.high } else { k.says };
        self.say(from);
    }
    fn sound(&self, what: What) {
        if self.sounds {
            voice::speak(self.kind.id, what);
        }
    }
    fn noise(&self, what: &'static str) {
        if self.sounds {
            voice::make_noise(what);
        }
    }
    fn mood(&mut self, m: Mood, seconds: u64) {
        self.mood = m;
        self.until = Instant::now() + Duration::from_secs(seconds);
        self.next = Instant::now();
    }
    /// On its way somewhere; then it only talks.
    fn busy(&self) -> bool {
        matches!(self.mood, Mood::Go | Mood::Build | Mood::Climb | Mood::Fall)
    }
    fn calm(&mut self, m: Mood, seconds: u64) {
        if !self.busy() {
            self.mood(m, seconds);
        }
    }
    /// Something moves quickly: the desktop should look after it more often.
    pub fn lively(&self) -> bool {
        self.ladder.is_some() || matches!(self.mood, Mood::Fall | Mood::Play | Mood::Eat)
    }
    /// Something is done with it: "stroke", "treat", "play", "tip", "talk", "climb", "sleep".
    pub fn act(&mut self, what: &str) {
        let k = self.kind;
        if let Some(g) = &mut self.guest {
            match what {
                "treat" => g.treats += 1,
                "stroke" => g.strokes += 1,
                "home" => return self.leave(None),
                _ => {}
            }
        }
        // (nobody is called away from the table)
        let eats = self.mood == Mood::Eat && what != "treat";
        match what {
            _ if eats => {}
            "treat" => {
                if self.busy() {
                    self.say(k.fed);
                } else if self.mood != Mood::Eat {
                    self.says = None;
                    self.meal = 0;
                    // where there is room for it
                    if let Some(p) = self.world.perch(self.on, self.size) {
                        let room = 17.0 * p.size as f32;
                        self.right = if self.right { self.at.0 + room <= p.x1 as f32 } else { self.at.0 - room < p.x0 as f32 };
                    }
                    self.mood(Mood::Eat, 30);
                }
            }
            "play" => {
                self.ball = if self.x < 0.5 { 0.85 } else { 0.15 };
                self.say(k.plays);
                // (where there is no room for a ball it is only glad)
                let room = self.world.perch(self.on, self.size).is_some_and(|p| p.span() > 30.0 * p.size as f32);
                self.calm(if room { Mood::Play } else { Mood::Happy }, if room { 12 } else { 5 });
                self.sound(What::Play);
            }
            "tip" => {
                self.say(TIPS);
                self.calm(Mood::Sit, 9);
            }
            "sleep" => {
                self.says = None;
                self.calm(Mood::Nap, 600);
            }
            "talk" => {
                if self.dice.roll(4) == 0 { self.say(of_the_hour()) } else { self.chat() }
                self.calm(Mood::Sit, 9);
                self.sound(What::Call);
            }
            "climb" => {
                if !self.busy() && !self.set_out(self.on == On::Ground) {
                    self.say(NOWHERE);
                    self.calm(Mood::Sit, 9);
                }
            }
            _ => {
                self.strokes += 1;
                // first pleasure, then something to say, a tip now and then
                match self.strokes % 6 {
                    1 | 2 | 4 => self.say(k.stroked),
                    3 if self.dice.roll(3) == 0 => self.say(of_the_hour()),
                    3 | 5 => self.chat(),
                    _ => self.say(TIPS),
                }
                self.calm(Mood::Happy, 6);
                self.sound(What::Happy);
            }
        }
    }
    /// What a right click offers.
    pub fn menu(&self) -> Vec<(String, &'static str)> {
        vec![
            (format!("Stroke {}", self.name), "stroke"),
            (format!("Give {} {}", self.name, self.kind.treat), "treat"),
            ("Play ball".into(), "play"),
            (if self.on == On::Ground { "Climb up somewhere" } else { "Come down" }.into(), "climb"),
            ("Say something".into(), "talk"),
            ("A tip, please".into(), "tip"),
            ("Good night".into(), "sleep"),
        ]
    }

    // --- up and down ---------------------------------------------------------------------------
    /// All the ways from here, up or down.
    fn ways(&self, up: bool) -> Vec<Plan> {
        let w = &self.world;
        let a = w.a;
        let Some(here) = w.perch(self.on, self.size) else { return vec![] };
        let wide = 7 * self.size;
        let mut v = vec![];
        let foot = |x: i32| here.middle(here.part(x as f32));
        let z = |on: On| w.windows.iter().position(|k| On::Window(k.0) == on).map_or(0, |i| i + 1);
        // no window in front of it, with whoever climbs there
        let clear = |to: On, r: Rect| self.on == On::Dock || to == On::Dock || !w.windows[z(self.on).max(z(to))..].iter().any(|k| k.1.hits(r));
        let ladder = |to: On, x: i32, top: i32, bottom: i32| {
            let r = Rect::new(x - wide / 2, top, wide, bottom - top);
            (r.x >= a.x && r.right() <= a.right() && bottom - top >= 30 && !w.covered && clear(to, r)).then(|| Plan { to, foot: foot(x), ladder: Some((x, top, bottom)), up, jump: (0.0, 0.0) })
        };
        let sides = |r: Rect| [r.x - wide / 2 - 3, r.right() + SHADOW + wide / 2 + 3];
        // the dock is left, right, above or below
        let dock = w.dock.and_then(|d| w.perch(On::Dock, self.size).map(|p| (d, p)));
        let beside = |d: Rect, p: &Perch| {
            if d.right() <= a.x { Some(a.x + 2 + wide / 2) } else if d.x >= a.right() { Some(a.right() - 2 - wide / 2) } else if d.bottom() <= a.y {
                let (lo, hi) = (p.x0.max(here.x0) + wide / 2, p.x1.min(here.x1) - wide / 2);
                (lo <= hi).then(|| (self.at.0 as i32).clamp(lo, hi))
            } else { None }
        };
        if up {
            for (id, r) in &w.windows {
                let to = On::Window(*id);
                let Some(p) = w.perch(to, self.size).filter(|_| to != self.on) else { continue };
                for (i, x) in sides(*r).into_iter().enumerate() {
                    let land = Rect::new(if i == 0 { p.x0 } else { p.x1 - 16 * p.size }, p.y - 12 * p.size, 16 * p.size, 12 * p.size - 2);
                    if x - wide / 2 >= here.x0 - 10 && x + wide / 2 <= here.x1 + 10 && clear(to, land) {
                        v.extend(ladder(to, x, p.y, here.y));
                    }
                }
            }
            if let Some((d, p)) = dock.filter(|_| self.on != On::Dock) {
                if d.y >= a.bottom() {
                    if self.on == On::Ground {
                        let x = self.at.0.clamp(p.middle(0.0), p.middle(1.0));
                        v.push(Plan { to: On::Dock, foot: x, ladder: None, up, jump: (0.0, -10.0) });
                    }
                } else if let Some(x) = beside(d, &p) {
                    if x - wide / 2 >= here.x0 - 10 && x + wide / 2 <= here.x1 + 10 {
                        v.extend(ladder(On::Dock, x, p.y, here.y));
                    }
                }
            }
            return v;
        }
        let ground = a.bottom() - 2;
        match self.on {
            On::Ground => {}
            On::Window(_) => {
                let r = w.windows[z(self.on) - 1].1;
                for (i, x) in sides(r).into_iter().enumerate() {
                    v.extend(ladder(On::Ground, x, here.y, ground));
                    if a.contains(x, here.y) {
                        v.push(Plan { to: On::Ground, foot: here.middle(i as f32), ladder: None, up, jump: (if i == 0 { -5.0 } else { 5.0 }, -9.0) });
                    }
                }
            }
            On::Dock => {
                let Some((d, p)) = dock else { return v };
                if d.y >= a.bottom() {
                    v.push(Plan { to: On::Ground, foot: self.at.0, ladder: None, up, jump: (0.0, -23.0) });
                } else {
                    v.extend(beside(d, &p).and_then(|x| ladder(On::Ground, x, here.y, ground)));
                    v.push(Plan { to: On::Ground, foot: self.at.0, ladder: None, up, jump: (if d.right() <= a.x { 7.0 } else if d.x >= a.right() { -7.0 } else { 0.0 }, -6.0) });
                }
            }
        }
        v
    }
    /// Go up (or down), if there is a way.
    fn set_out(&mut self, up: bool) -> bool {
        let v = self.ways(up);
        if v.is_empty() {
            return false;
        }
        let plan = v[self.dice.roll(v.len())].clone();
        let k = self.kind;
        if up && plan.ladder.is_some() {
            self.say(k.climbs);
        } else if !up && self.dice.roll(2) == 0 {
            self.say(DOWN);
        }
        self.plan = Some(plan);
        self.mood(Mood::Go, 60);
        true
    }
    fn fall(&mut self, speed: (f32, f32), dropped: bool) {
        if let Some(l) = &mut self.ladder {
            l.leaving = true;
        }
        self.speed = speed;
        self.dropped = dropped;
        self.from = (self.at.1, Some(self.on));
        if dropped {
            self.plan = None;
        }
        self.mood(Mood::Fall, 60);
    }
    /// The windows may have moved: what stands on one goes along with it, and
    /// falls when it is gone. True: it is somewhere else now.
    pub fn settle(&mut self, w: &World) -> bool {
        let before = (self.at, self.n);
        let changed = self.world != *w;
        if changed {
            self.world = w.clone();
            // the way it had in mind may be gone
            if let (Some(p), Mood::Go | Mood::Build | Mood::Climb) = (&self.plan, self.mood) {
                let same = |q: &Plan| (q.to, q.ladder) == (p.to, p.ladder);
                let still = p.ladder.is_none() || self.ways(p.up).iter().any(same);
                if !still {
                    if self.mood == Mood::Climb {
                        self.fall((0.0, 0.0), true);
                    } else {
                        self.plan = None;
                        if let Some(l) = &mut self.ladder {
                            l.leaving = true;
                        }
                        self.mood(Mood::Sit, 3);
                    }
                }
            }
        }
        if !matches!(self.mood, Mood::Climb | Mood::Fall) {
            match w.perch(self.on, self.size) {
                Some(p) => {
                    self.n = p.size;
                    self.at = (p.middle(self.x), p.y as f32);
                }
                None => self.fall((0.0, 0.0), true),
            }
        }
        (self.at, self.n) != before
    }
    fn land(&mut self, on: On) {
        self.on = on;
        self.plan = None;
        self.from.1 = None;
        if let Some(p) = self.world.perch(on, self.size) {
            self.x = p.part(self.at.0);
            self.n = p.size;
            self.at = (p.middle(self.x), p.y as f32);
        }
        let rest = self.dice.roll(5) as u64;
        self.mood(Mood::Sit, 4 + rest);
    }
    /// What it stands on, climbs between or falls past: the desktop draws it
    /// in front of all that.
    pub fn stands(&self) -> [On; 2] {
        if self.mood == Mood::Fall {
            return [On::Dock; 2];
        }
        self.ladder.as_ref().map_or([self.on; 2], |l| l.between)
    }

    pub fn place(&self) -> Rect {
        let n = self.n;
        let hop = match self.mood {
            Mood::Happy if self.step % 2 == 1 => n * 2,
            Mood::Play if self.step % 2 == 1 => n,
            _ => 0,
        };
        Rect::new(self.at.0 as i32 - 8 * n, self.at.1 as i32 - 12 * n - hop, 16 * n, 12 * n)
    }
    fn bubble(&self) -> Option<Rect> {
        let (lines, _) = self.says.as_ref()?;
        let (a, q, feet) = (self.world.a, self.place(), self.at.1 as i32);
        let w = lines.iter().map(|t| text_width(t)).max().unwrap_or(0).max(text_width(&self.called())) + 24;
        let h = 17 * lines.len() as i32 + 32;
        let y = feet - 18 * self.n - h - 4;
        let mut b = Rect::new((q.x + q.w / 2 - w / 2).clamp(a.x + 6, (a.right() - w - 8).max(a.x + 6)), y, w, h);
        if b.y < a.y + 2 {
            // high up there is no room over it: beside it, or else below
            (b.x, b.y) = match (q.right() + 10, q.x - 10 - w) {
                (x, _) if x + w + 8 <= a.right() => (x, feet - h - 2),
                (_, x) if x >= a.x + 6 => (x, feet - h - 2),
                _ => (b.x, feet + 12),
            };
            if b.y < a.y + 2 {
                (b.x, b.y) = ((q.x + q.w / 2 - w / 2).clamp(a.x + 6, (a.right() - w - 8).max(a.x + 6)), feet.max(a.y) + 12);
            }
        }
        Some(b)
    }
    /// All the room it takes now.
    pub fn room(&self) -> Rect {
        let q = self.place();
        let feet = self.at.1 as i32;
        let mut z = Rect::new(q.x - 4, feet - 19 * self.n - 12, q.w + 14, 19 * self.n + 16);
        if self.mood == Mood::Play {
            z = z.or(self.ball_box());
        }
        if self.mood == Mood::Eat {
            z = z.or(self.food_box().inset(-self.n)).or(self.food_box().shift(0, -12 * self.n));
        }
        if let Some(l) = &self.ladder {
            z = z.or(l.part(7 * self.size).inset(-3));
        }
        self.bubble().map_or(z, |b| z.or(Rect::new(b.x, b.y, b.w + 4, b.h + 18)))
    }
    /// Its food, in front of its nose.
    fn food_box(&self) -> Rect {
        let (n, x) = (self.n, self.at.0 as i32);
        let high = (FALLS - self.meal).max(0);
        Rect::new(if self.right { x + 7 * n } else { x - 15 * n }, self.at.1 as i32 - 6 * n - high * high * n / 4, 8 * n, 6 * n)
    }
    fn draw_food(&self, c: &mut Canvas) {
        let (b, n, f) = (self.food_box(), self.n, &self.kind.food);
        // what is left of it is always right at the nose
        let eaten = ((self.meal - FALLS) / 2).clamp(0, BITES) * 8 / BITES;
        for (j, row) in f.art.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                let from = if self.right { i as i32 } else { 7 - i as i32 };
                let p = match ch {
                    b'#' => 0x2a1d2e,
                    b'o' => f.colour,
                    b's' => mix(f.colour, 0x2a1d2e, 90),
                    b'w' => mix(f.colour, 0xffffff, 130),
                    b'g' => 0x5fae3c,
                    b'b' => 0x7a4a24,
                    b'e' => 0x16121c,
                    _ => continue,
                };
                if from >= eaten {
                    let i = i as i32 - if self.right { eaten } else { -eaten };
                    c.fill(Rect::new(b.x + i * n, b.y + j as i32 * n, n, n), p);
                }
            }
        }
        // crumbs
        if self.meal > FALLS && self.meal % 2 == 0 {
            for i in 0..4 {
                let k = crate::look::hash(self.meal, i);
                let (dx, dy) = ((k % 7) as i32 - 2, (k / 7 % 5) as i32);
                let x = if self.right { b.x + (dx - 1) * n } else { b.right() - dx * n };
                c.fill(Rect::new(x, b.bottom() - (dy + 1) * n, n, n), mix(f.colour, 0xffffff, if i % 2 == 0 { 60 } else { 0 }));
            }
        }
    }
    fn ball_box(&self) -> Rect {
        let n = 5 * self.n;
        let (x0, x1) = self.world.perch(self.on, self.size).map_or((0, n), |p| (p.x0, p.x1));
        Rect::new(x0 + ((x1 - x0 - n).max(0) as f32 * self.ball) as i32, self.at.1 as i32 - n - [0, 3, 5, 3][self.step % 4] * self.n * 2, n, n + 12 * self.n)
    }

    /// Whether it looks different now. `away`: nobody has touched anything for
    /// a while; `pointer`: where that is; `quiet`: it should not begin to talk.
    pub fn tick(&mut self, away: bool, pointer: (i32, i32), quiet: bool) -> bool {
        if self.gone {
            return false;
        }
        let now = Instant::now();
        let mut new = false;
        // a ladder nobody needs any more
        if let Some(l) = self.ladder.as_mut().filter(|l| l.leaving && l.next <= now) {
            l.shown -= l.step();
            l.next = now + Duration::from_millis(60);
            new = true;
            if l.shown <= 0 {
                self.ladder = None;
            }
        }
        if now < self.next {
            return new;
        }
        let quick = self.kind.quick * [0.7, 1.0, 1.4][self.temper];
        self.next = now
            + Duration::from_millis(match self.mood {
                Mood::Walk | Mood::Go => 140,
                Mood::Play => 90,
                Mood::Happy => 220,
                Mood::Eat => if self.meal < FALLS { 50 } else { 210 },
                Mood::Build => 60,
                Mood::Climb => 110,
                Mood::Fall => 35,
                _ => 500,
            });
        if self.says.as_ref().is_some_and(|s| s.1 <= now) {
            self.says = None;
            new = true;
        }
        if now >= self.speak_at {
            self.speak_later();
            if !quiet && !away && !matches!(self.mood, Mood::Nap | Mood::Eat) && !self.busy() {
                match self.dice.roll(10) {
                    0 | 1 => self.say(TIPS),
                    2 | 3 => self.say(of_the_hour()),
                    _ => self.chat(),
                }
                self.sound(What::Call);
                new = true;
            }
        }
        // (what it stood on may be gone while it falls)
        if self.leaving && !self.busy() {
            if self.on != On::Ground {
                self.fall((0.0, -8.0), false);
                self.from.1 = Some(self.on);
                return true;
            }
            // straight to the edge
            let far = 11.0 * quick.max(0.8) / self.world.perch(On::Ground, self.size).map_or(800.0, |p| p.span());
            self.mood = Mood::Walk;
            self.next = now + Duration::from_millis(110);
            self.step += 1;
            self.x += if self.right { far } else { -far };
            if !(0.0..=1.0).contains(&self.x) {
                self.x = self.x.clamp(0.0, 1.0);
                (self.gone, self.says) = (true, None);
            }
            return true;
        }
        let Some(here) = self.world.perch(self.on, self.size).or_else(|| self.world.perch(On::Ground, self.size)) else { return new };
        // towards the pointer, when that is near
        let to = here.part(pointer.0 as f32);
        let near = (self.at.1 as i32 - pointer.1).abs() < 220;
        let chase = self.follows && !away && near && (to - self.x).abs() * here.span() > 50.0 && matches!(self.mood, Mood::Sit | Mood::Walk) && self.says.is_none();
        if chase {
            self.right = to > self.x;
            self.mood = Mood::Walk;
            self.until = now + Duration::from_secs(1);
        }
        if now >= self.until {
            if self.busy() {
                // (it did not get there)
                self.plan = None;
                self.on = On::Ground;
                self.land(On::Ground);
                return true;
            }
            let roll = self.dice.roll(10);
            let (nap, walk) = [(6, 8), (3, 7), (1, 7)][self.temper];
            self.mood = if away || roll < nap { Mood::Nap } else if roll < walk { Mood::Walk } else { Mood::Sit };
            self.right = if self.x < 0.15 { true } else if self.x > 0.85 { false } else { self.dice.roll(2) == 0 };
            self.until = now + Duration::from_secs(match self.mood { Mood::Walk => 3, Mood::Nap => 20, _ => 6 } + self.dice.roll(8) as u64);
            new = true;
            if self.climbs && !quiet && self.mood != Mood::Nap && self.dice.roll([6, 4, 3][self.temper]) == 0 {
                // from up there further up, or down again
                let up = self.on == On::Ground || self.dice.roll(3) == 0;
                if self.set_out(up) {
                    return true;
                }
            }
        }
        self.step += 1;
        match self.mood {
            Mood::Walk => {
                self.x += if self.right { 6.0 } else { -6.0 } * quick / here.span();
                if !(0.0..=1.0).contains(&self.x) {
                    self.x = self.x.clamp(0.0, 1.0);
                    self.right = !self.right;
                }
                self.at.0 = here.middle(self.x);
                true
            }
            Mood::Play => {
                self.right = self.ball > self.x;
                let far = 16.0 * quick.max(0.6) / here.span();
                self.x = (self.x + if self.right { far } else { -far }).clamp(0.0, 1.0);
                self.at.0 = here.middle(self.x);
                if (self.ball - self.x).abs() < far.max(0.035) {
                    // it kicks the ball away again
                    self.noise("ball");
                    self.ball = if self.right { 0.98 - 0.3 * (self.dice.roll(100) as f32 / 100.0) } else { 0.02 + 0.3 * (self.dice.roll(100) as f32 / 100.0) };
                    if (self.ball - self.x).abs() < 0.12 {
                        self.ball = 1.0 - self.ball;
                    }
                }
                true
            }
            Mood::Go => {
                let Some(p) = self.plan.clone() else { return true };
                let (d, far) = (p.foot - self.at.0, 9.0 * quick.max(0.6));
                if d.abs() > far {
                    self.right = d > 0.0;
                    self.x = here.part(self.at.0 + d.signum() * far);
                    self.at.0 = here.middle(self.x);
                    return true;
                }
                self.x = here.part(p.foot);
                match p.ladder {
                    Some((x, top, bottom)) => {
                        self.ladder = Some(Ladder { x, top, bottom, shown: 0, up: p.up, leaving: false, between: [self.on, p.to], next: now });
                        self.right = x as f32 >= self.at.0;
                        self.mood(Mood::Build, 60);
                    }
                    None => {
                        self.right = p.jump.0 >= 0.0;
                        self.fall(p.jump, false);
                    }
                }
                true
            }
            Mood::Build => {
                let Some(l) = &mut self.ladder else { return true };
                l.shown = (l.shown + l.step()).min(l.high());
                if l.shown == l.high() {
                    self.at.0 = l.x as f32;
                    self.n = self.size;
                    self.noise("wood");
                    self.mood(Mood::Climb, 90);
                }
                true
            }
            Mood::Climb => {
                let Some((p, (_, top, bottom))) = self.plan.as_ref().and_then(|p| Some((p.clone(), p.ladder?))) else { return true };
                let far = 2.0 * self.size as f32 * quick.max(0.55);
                if self.step % 3 == 0 {
                    self.noise("step");
                }
                self.at.1 += if p.up { -far } else { far };
                if p.up && self.at.1 <= top as f32 || !p.up && self.at.1 >= bottom as f32 {
                    if let Some(l) = &mut self.ladder {
                        l.leaving = true;
                    }
                    self.right = self.world.perch(p.to, self.size).is_some_and(|q| q.part(self.at.0) < 0.5);
                    self.land(p.to);
                    if p.up && self.dice.roll(2) == 0 {
                        self.say(self.kind.high);
                    }
                }
                true
            }
            Mood::Fall => {
                let (x, y) = self.at;
                self.speed.1 = (self.speed.1 + 3.0).min(34.0);
                self.at = (x + self.speed.0, y + self.speed.1);
                let into = self.plan.as_ref().map(|p| p.to).filter(|t| *t == On::Dock);
                let all = [On::Ground].into_iter().chain(self.world.windows.iter().map(|w| On::Window(w.0)));
                let on = match into {
                    Some(t) => vec![t],
                    None => all.filter(|o| self.dropped || Some(*o) != self.from.1).collect(),
                };
                let on = on.into_iter().filter_map(|o| self.world.perch(o, self.size).map(|p| (p, o)))
                    .filter(|(p, o)| self.speed.1 > 0.0 && p.y as f32 <= self.at.1 && (p.y as f32 >= y - 1.0 || matches!(o, On::Ground | On::Dock)) && (matches!(o, On::Ground | On::Dock) || (p.x0..p.x1).contains(&(self.at.0 as i32))))
                    .min_by_key(|(p, _)| p.y);
                if let Some((p, o)) = on {
                    let deep = p.y as f32 - self.from.0;
                    let dropped = self.dropped;
                    self.land(o);
                    self.noise("land");
                    if dropped && deep > 60.0 {
                        self.say(FELL);
                    }
                }
                true
            }
            Mood::Happy => true,
            Mood::Eat => {
                self.meal += 1;
                if self.meal == FALLS {
                    self.sound(What::Eat);
                }
                if self.meal >= FALLS + 2 * BITES + 1 {
                    self.say(self.kind.fed);
                    self.mood(Mood::Happy, 5);
                }
                true
            }
            Mood::Nap => new || self.step % 2 == 0,
            // it blinks now and then
            Mood::Sit => new || self.step % 9 < 2,
        }
    }

    pub fn draw(&self, c: &mut Canvas, l: &Look) {
        let q = self.place();
        if self.gone || !self.room().hits(c.clip()) {
            return;
        }
        let (n, feet) = (self.n, self.at.1 as i32);
        if let Some(k) = &self.ladder {
            // two poles and the rungs, always at the same height
            let r = k.part(7 * self.size);
            let (wood, line, pole) = (0xc98a4b, 0x2a1d2e, self.size.max(3));
            let mut y = k.bottom - 2 * self.size;
            while y > r.y + 2 {
                if y + pole <= r.bottom() {
                    c.fill(Rect::new(r.x + 1, y - 1, r.w - 2, pole + 1), line);
                    c.fill(Rect::new(r.x + 1, y, r.w - 2, pole - 1), mix(wood, 0xffffff, 40));
                }
                y -= 4 * self.size;
            }
            for x in [r.x, r.right() - pole] {
                c.fill(Rect::new(x - 1, r.y - 1, pole + 2, r.h + 2), line);
                c.fill(Rect::new(x, r.y, pole, r.h), wood);
            }
        }
        if !matches!(self.mood, Mood::Climb | Mood::Fall) {
            c.shade(Rect::new(q.x + 2 * n, feet - 2, q.w - 4 * n, 4), 0, 90);
        }
        if self.mood == Mood::Play {
            let b = self.ball_box();
            let b = Rect::new(b.x, b.y, 5 * n, 5 * n);
            c.round(b, 2 * n, 0x2a1d2e);
            c.round(b.inset(n.min(2)), 2 * n, l.accent);
            c.fill(Rect::new(b.x + n, b.y + 2 * n, 3 * n, n), 0xffffff);
        }
        let frame = match self.mood {
            Mood::Walk | Mood::Play | Mood::Go | Mood::Climb => 1 + self.step % 2,
            Mood::Nap => 3,
            Mood::Fall => 1,
            // it bites: the head goes down
            Mood::Eat if self.meal >= FALLS && self.meal % 2 == 0 => 5,
            Mood::Sit if self.step % 9 == 0 => 4,
            Mood::Happy if self.step % 4 > 1 => 4,
            _ => 0,
        };
        picture(c, q.x, q.y, n, self.kind, self.coat, frame, self.right);
        if self.mood == Mood::Eat {
            self.draw_food(c);
        }
        if self.mood == Mood::Nap {
            for i in 0..1 + (self.step / 2 % 3) as i32 {
                c.text(q.x + q.w / 2 + i * 9, q.y - 2 - i * 9, "z", l.glow);
            }
        }
        if self.mood == Mood::Happy {
            for i in 0..3 {
                let up = (self.step as i32 * 3 + i * 7) % 20;
                let (x, y) = (q.x + q.w / 2 - 12 + i * 11, feet - 12 * n - 2 - up);
                for (dx, dy, w) in [(0, 0, 2), (4, 0, 2), (-1, 1, 8), (-1, 2, 8), (0, 3, 6), (1, 4, 4), (2, 5, 2)] {
                    c.fill(Rect::new(x + dx, y + dy, w, 1), 0xf0506a);
                }
            }
        }
        if let (Some(b), Some((lines, _))) = (self.bubble(), &self.says) {
            c.chip_line(b, crate::desk::rim(l), l.panel);
            let x = (q.x + q.w / 2).clamp(b.x + 12, b.right() - 14);
            for i in 0..if b.bottom() <= q.y + n * 4 && b.x < q.x + q.w / 2 && b.right() > q.x + q.w / 2 { 7 } else { 0 } {
                c.fill(Rect::new(x - 6 + i, b.bottom() - 1 + i, 13 - 2 * i, 1), crate::desk::rim(l));
                if i < 6 {
                    c.fill(Rect::new(x - 5 + i, b.bottom() - 1 + i, 11 - 2 * i, 1), l.panel);
                }
            }
            c.text(b.x + 12, b.y + 7, &self.called(), l.accent);
            for (i, t) in lines.iter().enumerate() {
                c.text(b.x + 12, b.y + 24 + 17 * i as i32, t, l.text);
            }
        }
    }
}

// --- their page in Settings -----------------------------------------------------------------------------------
type Row = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]);
const ROWS: [Row; 9] = [
    ("pet_size", "How large", "4", &[("2", "Tiny"), ("3", "Small"), ("4", "Medium"), ("6", "Large")]),
    ("pet_temper", "Temperament", "1", &[("0", "Sleepy"), ("1", "As it comes"), ("2", "Lively")]),
    ("pet_talk", "Says something", "1", &[("0", "When stroked"), ("1", "Now and then"), ("2", "Often")]),
    ("pet_friends", "Friends", "0", &[("0", "None"), ("1", "One"), ("2", "Two")]),
    ("pet_climb", "Climbs on windows", "1", &[("0", "No"), ("1", "Yes")]),
    ("pet_follow", "Comes to the pointer", "0", &[("0", "No"), ("1", "Yes")]),
    ("pet_visits", "Visits", "0", &[("0", "Off"), ("1", "On")]),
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
    /// Its voice, if they may be heard.
    fn hear(&self) {
        if ROWS.iter().zip(&self.v).any(|(r, v)| r.0 == "pet_sound" && v == "1") {
            voice::speak(KINDS[self.kind].id, What::Call);
        }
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
    const HIGH: i32 = 256 + 40 * (ROWS.len() as i32 - 1) + 10;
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
        c.text_fit(f.right() + 14, f.y + 8, r.right() - f.right() - 30, &format!("Likes {}. Says \"{}\"", k.treat, k.sound), l.dim);
        for (i, (key, label, _, v)) in ROWS.iter().enumerate().filter(|(_, r)| !r.0.is_empty()) {
            let _ = key;
            c.text(o.x + 18, o.y + HEAD + 264 + 40 * i as i32, label, l.text);
            for (n, (id, t)) in v.iter().enumerate() {
                button(c, PetPage::choice(i as i32, n as i32).shift(o.x, o.y), t, l, *id == self.v[i]);
            }
        }
        c.set_clip(old);
        let high = PetPage::HIGH;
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
                self.top = (self.top + n * 12).clamp(0, (PetPage::HIGH - (r.h - HEAD)).max(0));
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
                self.hear();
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
                    if *k == "pet_sound" {
                        self.hear();
                    }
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
            assert!(k.says.len() >= 60 && k.stroked.len() >= 20 && k.fed.len() >= 12 && k.plays.len() >= 12 && k.climbs.len() >= 6 && k.high.len() >= 8 && k.coats.len() >= 4, "{}", k.id);
            all.extend(k.says.iter().chain(k.stroked).chain(k.fed).chain(k.plays).chain(k.climbs).chain(k.high).copied());
            // the font has every letter, and a bubble stays small
            assert!(all.iter().all(|t| wrap(t, 240).len() <= 5), "{}", k.id);
        }
        all.extend(TIPS.iter().chain(FELL).chain(NOWHERE).chain(DOWN).copied());
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "something is said by two of them");
    }

    fn world() -> World {
        // the dock at the left; a window in the middle, one at the upper edge, one in front of both
        World { a: Rect::new(56, 0, 1224, 800), windows: vec![(1, Rect::new(300, 300, 400, 300)), (2, Rect::new(760, 10, 380, 250)), (3, Rect::new(500, 420, 300, 200))], dock: Some(Rect::new(0, 420, 54, 200)), covered: false }
    }
    fn hurry(p: &mut Pet, w: &World) {
        p.next = Instant::now();
        if let Some(l) = &mut p.ladder {
            l.next = p.next;
        }
        p.settle(w);
        p.tick(false, (300, 390), true);
        p.settle(w);
    }

    #[test]
    fn they_stay_on_the_desktop() {
        let w = World { a: Rect::new(56, 0, 584, 400), ..World::default() };
        for (i, k) in KINDS.iter().enumerate() {
            let mut p = Pet::new(k, 1, "Bo".into(), &Settings::load(), i);
            for n in 0..300 {
                hurry(&mut p, &w);
                if n % 40 == 0 {
                    p.act(["stroke", "treat", "play", "tip", "talk", "climb", "sleep", "stroke"][n / 40]);
                }
                let q = p.place();
                assert!(q.x >= w.a.x && q.right() <= w.a.right() && q.bottom() <= w.a.bottom(), "{} {:?}", k.id, q);
                p.draw(&mut Canvas::new(640, 400), &LOOKS[0]);
            }
        }
    }

    #[test]
    fn they_climb_up_and_come_down_again() {
        let w = world();
        for (i, k) in KINDS.iter().enumerate() {
            let mut been = vec![];
            let mut p = Pet::new(k, 0, "Bo".into(), &Settings::load(), i);
            p.settle(&w);
            assert!(p.on == On::Ground && p.ways(true).iter().all(|q| q.ladder.is_some()) && p.ways(false).is_empty());
            // on each window that has room beside it, and in the dock
            let all = [On::Ground, On::Window(1), On::Window(2), On::Window(3), On::Dock];
            for _ in 0..600 {
                if all.iter().all(|o| been.contains(o)) {
                    break;
                }
                p.act("climb");
                let mut n = 0;
                while p.busy() {
                    hurry(&mut p, &w);
                    // it stays in sight, whatever it does
                    assert!(Rect::new(0, 0, 1280, 800).contains(p.at.0 as i32, p.at.1 as i32 - 1), "{} {:?} {:?}", k.id, p.at, p.mood);
                    if n % 50 == 0 {
                        p.draw(&mut Canvas::new(1280, 800), &LOOKS[0]);
                    }
                    n += 1;
                    assert!(n < 2000, "{} does not get there: {:?} {:?} {:?}", k.id, p.mood, p.at, p.plan);
                }
                been.push(p.on);
            }
            for on in all {
                assert!(been.contains(&on), "{} was never on {:?}: {:?}", k.id, on, been);
            }
        }
    }

    #[test]
    fn they_eat_what_they_get() {
        let w = world();
        for (i, k) in KINDS.iter().enumerate() {
            assert!(k.food.art.iter().all(|r| r.len() == 8 && r.bytes().all(|b| b"#oswgbe.".contains(&b))), "{}", k.id);
            let mut p = Pet::new(k, 0, "Bo".into(), &Settings::load(), i);
            for x in [0.0, 0.5, 1.0] {
                p.settle(&w);
                p.x = x;
                p.settle(&w);
                p.act("treat");
                assert!(p.mood == Mood::Eat && p.says.is_none());
                let mut n = 0;
                while p.mood == Mood::Eat {
                    let f = p.food_box();
                    assert!(f.x >= w.a.x && f.right() <= w.a.right() && p.room().or(f) == p.room(), "{} {:?}", k.id, f);
                    p.act("stroke");
                    hurry(&mut p, &w);
                    p.draw(&mut Canvas::new(1280, 800), &LOOKS[0]);
                    n += 1;
                    assert!(n < 50);
                }
                assert!(p.mood == Mood::Happy && p.says.is_some());
            }
        }
    }

    #[test]
    fn they_ride_on_windows_and_fall_when_those_are_gone() {
        let mut w = world();
        let mut p = Pet::new(&KINDS[0], 0, "Bo".into(), &Settings::load(), 0);
        p.settle(&w);
        p.land(On::Window(1));
        p.settle(&w);
        let at = p.at;
        assert_eq!(at.1, 301.0);
        w.windows[0].1 = w.windows[0].1.shift(40, 25);
        assert!(p.settle(&w));
        assert_eq!(p.at, (at.0 + 40.0, at.1 + 25.0));
        // too near to the upper edge: in the title bar
        w.windows[0].1.y = 4;
        p.settle(&w);
        assert!(p.at.1 == (4 + TITLE_H) as f32 && p.n == 2 && p.place().y >= 0);
        w.windows[0].1.y = 300;
        w.windows.remove(0);
        p.settle(&w);
        assert_eq!(p.mood, Mood::Fall);
        for _ in 0..60 {
            hurry(&mut p, &w);
        }
        assert!(!p.busy() && p.on != On::Window(1), "{:?}", p.on);
        // half way up the window goes away
        p.land(On::Ground);
        while p.mood != Mood::Climb {
            if !p.busy() {
                p.act("climb");
            }
            hurry(&mut p, &w);
        }
        let empty = World { windows: vec![], dock: None, ..w };
        for _ in 0..80 {
            hurry(&mut p, &empty);
        }
        assert!(p.on == On::Ground && !p.busy() && p.ladder.is_none());
        p.act("climb");
        assert!(!p.busy() && p.says.is_some());
    }

    #[test]
    fn every_side_of_the_screen_can_have_the_dock() {
        for (a, d) in [(Rect::new(0, 0, 1224, 800), Rect::new(1226, 420, 54, 200)), (Rect::new(0, 56, 1280, 744), Rect::new(500, 0, 300, 50)), (Rect::new(0, 0, 1280, 744), Rect::new(500, 746, 300, 50))] {
            let w = World { a, windows: vec![], dock: Some(d), covered: false };
            for size in ["2", "4", "6"] {
                let mut p = Pet::new(&KINDS[1], 0, "Bo".into(), &Settings::load(), 0);
                p.size = size.parse().unwrap();
                p.settle(&w);
                for on in [On::Dock, On::Ground, On::Dock, On::Ground] {
                    p.act("climb");
                    let mut n = 0;
                    while p.busy() && n < 2000 {
                        hurry(&mut p, &w);
                        n += 1;
                    }
                    assert_eq!(p.on, on, "{:?} {}", d, size);
                    assert!(on == On::Ground || d.inset(-1).contains(p.place().x, p.place().y), "{:?} {:?}", p.place(), d);
                }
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
