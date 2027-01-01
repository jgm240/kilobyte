//! For people who are new here: the first look around, answers to "How do
//! I…?", Settings with pictures, programs to get, notes that stick to the
//! desktop, and a cat.
use crate::edit::{Area, Field};
use crate::gfx::{corner, fit, luma, mix, wrap, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::{home, wallpaper, Look, Settings, LOOKS};
use crate::natives::{button, scroll_mark, well, Ask, Mouse, Native};
use crate::sys;
use crate::tune::{light, TABS};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const LIB: &str = "/usr/lib/kilobyte";

/// What people want to do, for the first page of Programs: program, words, more.
pub const TASKS: [(&str, &str, &str); 14] = [
    ("mb:browser", "Go on the Internet", "Web pages, videos, web mail"),
    ("mb:mail", "Write an email", "Read and answer your mail"),
    ("mb:edit", "Write something", "A letter, a list, an idea"),
    ("mb:files", "Open my files", "Documents, downloads, photos"),
    ("mb:view", "Look at pictures", "Photos in your Pictures folder"),
    ("mb:music", "Listen to music", "Songs in your Music folder"),
    ("Video", "Watch a video", "Films in your Videos folder"),
    ("mb:solitaire", "Play a game", "Solitaire; more under Games"),
    ("mb:paint", "Draw a picture", "Pixel Paint"),
    ("mb:calc", "Work something out", "The calculator"),
    ("mb:shop", "Get more programs", "Office, photos, school, games"),
    ("mb:looks", "Make it look nice", "Colours and wallpaper"),
    ("mb:settings", "Change a setting", "Wi-Fi, printer, users and more"),
    ("mb:help", "Get help", "How do I…?"),
];

/// Other words people look for, for the search in Programs.
pub fn words(id: &str) -> &'static str {
    match id {
        "mb:browser" => "internet online surf website www google search chromium chrome firefox videos",
        "mb:web" => "internet website surf",
        "mb:mail" => "mail post letter message inbox",
        "mb:edit" => "write letter document text word type",
        "mb:files" => "folder document download explorer finder",
        "mb:view" => "photo image foto album",
        "mb:music" => "song mp3 audio play album",
        "Video" => "film movie watch play mp4 dvd",
        "YouTube" => "film movie watch clip",
        "mb:paint" => "draw picture art colour",
        "mb:calc" => "sum plus count maths number",
        "mb:sheet" => "table budget list excel numbers",
        "mb:shop" => "install download app application software store more",
        "mb:looks" => "theme colour color background wallpaper design pointer cursor dark screensaver",
        "mb:settings" => "control panel options configure preferences wifi",
        "mb:help" => "manual how question problem support",
        "mb:monitor" => "task manager slow busy memory hang",
        "mb:sticky" => "remember memo reminder post",
        "mb:todo" => "task list shopping remember reminder checklist",
        "mb:journal" => "diary day write memory",
        "mb:weather" => "rain sun temperature forecast umbrella",
        "mb:cast" => "miracast television tv projector beamer cast mirror wireless display wifi direct phone screen presentation",
        "mb:remote" => "rdp remote desktop windows xrdp ssh terminal server work office vpn far away",
        "mb:news" => "newspaper articles rss atom feeds blog headlines read",
        "mb:podcasts" => "podcast radio episode listen stream rss show talk",
        "mb:convert" => "unit measure inches cups celsius fahrenheit kilometres miles",
        "mb:world" => "time zone country abroad",
        "mb:cards" => "learn vocabulary study language school exam",
        "mb:piano" => "keyboard instrument song sound",
        "mb:haptics" => "haptic haptics buzz vibrate vibration taptic force touch trackpad feel",
        "mb:recorder" => "microphone voice memo dictate audio",
        "mb:rewind" => "time machine versions old earlier restore undo history lost deleted",
        "mb:phone" => "mobile transfer photos pictures qr send receive share cable iphone android",
        "mb:maker" => "create level editor platform jump run design make own",
        "mb:breathe" => "calm relax sleep stress meditation",
        "mb:merge" => "numbers 2048 puzzle",
        "mb:bricks" => "ball breakout paddle",
        "mb:puzzle" => "jigsaw slide picture",
        "mb:trash" => "delete deleted recycle bin restore undo",
        "USB" => "stick flash drive memory card pendrive",
        "Print" => "printer paper",
        "Backup" => "copy save safe restore",
        "Shutdown" => "off quit exit power turn",
        "Users" => "account child family login",
        _ => "",
    }
}

pub struct Topic {
    pub title: &'static str,
    words: &'static str,
    text: &'static str,
    /// Buttons: what they say and what they start.
    go: &'static [(&'static str, &'static str)],
}
const fn topic(title: &'static str, words: &'static str, text: &'static str, go: &'static [(&'static str, &'static str)]) -> Topic {
    Topic { title, words, text, go }
}

pub const TOPICS: &[Topic] = &[
    topic("Find my way around", "start begin desktop dock programs new first", "The strip at the side of the screen is the dock. The M at its start opens Programs: everything this computer can do. Below it are the programs you use most; one click starts them.\n\nPress the key with the logo (between Ctrl and Alt) to open Programs, then just type what you want: \"music\", \"letter\", \"wifi\".\n\nRight-click almost anything to see what you can do with it.", &[("Open the first look around", "mb:welcome")]),
    topic("Go on the Internet", "web browser online website surf", "Open the Browser (the globe in the dock) and type an address or what you are looking for at the top.\n\nIf pages do not load, the computer may not be connected: look at the small bars near the clock.", &[("Open the Browser", "mb:browser"), ("Wi-Fi settings", "Settings:Wi-Fi")]),
    topic("Connect to Wi-Fi", "wifi wireless network internet password router", "Open the Wi-Fi settings, switch Wi-Fi on, choose the name of your network and type its password. It is often printed on the back of your router.\n\nThe computer remembers it and connects by itself next time. With a network cable there is nothing to set up.", &[("Wi-Fi settings", "Settings:Wi-Fi")]),
    topic("Write a letter", "document text type editor word", "Open the Editor and type. Save it with the Save button or Ctrl+S, and give it a name you will know again, such as \"letter to Anna\".\n\nFor letters with pictures and different fonts, get an office program from Get Programs.", &[("Open the Editor", "mb:edit"), ("Get Programs", "mb:shop")]),
    topic("Find a file again", "search lost where document saved", "Press Ctrl+Space and type a part of its name, or a word that is in it.\n\nWhat you worked on lately is also in Programs, under Recent files.", &[("Open Find", "mb:find")]),
    topic("Get back something I threw away", "delete deleted trash undo restore recycle", "Nothing is gone at once. Right after throwing something away, a note offers \"Put back\".\n\nLater, open the Trash on the desktop, choose it and put it back where it was. Only emptying the trash deletes things for good.", &[("Open the Trash", "mb:trash")]),
    topic("Look at my photos", "picture image camera album", "Put them into the folder Pictures. The Picture Viewer shows them one after another with the arrow keys, and \"As wallpaper\" puts one on your desktop.", &[("Open the Picture Viewer", "mb:view"), ("Open Files", "mb:files")]),
    topic("Listen to music", "song mp3 cd audio", "Put your songs into the folder Music, then open Music and click one. The keys for louder and quieter work everywhere.", &[("Open Music", "mb:music")]),
    topic("Watch a video", "film movie dvd youtube", "Films in the folder Videos open in the Video Player. Videos on the web play in the Browser. DVDs open in the Disc Player.", &[("Video Player", "Video"), ("Browser", "mb:browser")]),
    topic("Send an email", "mail post message account", "If you read your mail on a web page, open it in the Browser as usual.\n\nTo have it in a program of its own, open Email. The first time it asks for your address and password. Some mail providers want an \"app password\" that you make on their web page.", &[("Open Email", "mb:mail"), ("Browser", "mb:browser")]),
    topic("Print something", "printer paper page", "Switch the printer on and add it once under Printers. Most printers on your network or on a USB cable are found by themselves.\n\nThen choose Print, or in the Browser press Ctrl+P.", &[("Printers", "Settings:Printers"), ("Print a file", "Print")]),
    topic("Use a USB stick", "flash drive memory card copy eject", "Plug it in and its folder opens. It is on the desktop and in Files, on the left.\n\nBefore you pull it out, click the small sign next to its name in Files (or the right mouse button on its picture, \"Take out\") and wait until you are told that you can. Then everything is really written to it.\n\nSticks and discs in Settings: whether they open by themselves.", &[("Open Files", "mb:files"), ("Sticks and discs", "Settings:Plugged")]),
    topic("Copy and paste", "clipboard ctrl cut move text", "Mark text by dragging the mouse over it. Ctrl+C copies it, Ctrl+V puts it where you are typing, Ctrl+X takes it away and remembers it.\n\nThe same works for files in Files. In the Terminal it is Ctrl+Shift+C and Ctrl+Shift+V.\n\nFor something you copied earlier, press the logo key and V.", &[]),
    topic("Move windows and make them larger", "window resize maximise full screen side", "Drag a window by its title. Pull at an edge or a corner to change its size.\n\nThe buttons at its top right: the line puts it away, the square makes it as large as the screen (and back), the cross closes it.\n\nDrag it to the left or right edge of the screen and it fills that half: good for looking at two things at once.", &[]),
    topic("Find a window that is gone", "lost hidden minimised disappeared workspace", "A program that is open has a small mark next to its picture in the dock. Click the picture and its window comes back.\n\nIf not, look at the four little squares near the clock: each is a desktop of its own. A dot means there are windows. Alt+Tab goes through all open windows.", &[]),
    topic("Make everything larger", "small text size eyes read zoom big bigger larger glasses", "In Looks, under Desktop, choose 2 x or 3 x for the size of the pixels: text, pictures and buttons all grow. The pointer can be made larger there, too.\n\nThe look \"Contrast\" is black, white and yellow, for people who do not see well.", &[("Open Looks", "mb:looks"), ("Accessibility", "Settings:Access")]),
    topic("Change the colours and wallpaper", "background theme design picture dark light", "Open Looks. Click a look, an accent colour or a wallpaper: it changes at once, and you can always change it back.\n\nFor your own photo, open it and press \"As wallpaper\".", &[("Open Looks", "mb:looks")]),
    topic("Make it louder or quieter", "sound volume mute speaker headphones no", "Use the loudness keys on the keyboard, or click the little loudspeaker near the clock and drag the bar.\n\nNo sound at all? Open Sound and look whether something is muted.", &[("Open Sound", "mb:sound")]),
    topic("Take a picture of the screen", "screenshot print capture part window area crop snip", "Print (also PrtSc) takes the whole screen, Alt+Print the window you are using.\n\nShift+Print, or Screenshot in the panel near the clock, lets you choose: the screen stands still, and you drag over a part or click a window. \"In 5 seconds\" gives you time to open a menu first.\n\nThe picture is saved in your folder Pictures. Ctrl+V also puts it straight into a letter in LibreOffice or an email in the Browser.", &[("Open the Picture Viewer", "mb:view")]),
    topic("Get more programs", "install app software download games", "Get Programs has programs chosen for you: for the office, photos, learning, and games. Click Get and type your password; the program then is in Programs, under More.\n\nThey are all free.", &[("Get Programs", "mb:shop")]),
    topic("Turn the computer off", "shut down power restart sleep exit", "Save your work, open Programs and click \"Shut down\" at the bottom. Wait until the screen is dark.\n\nPlease do not just pull the plug: something may still be being saved.", &[("Shut down…", "Shutdown")]),
    topic("Lock the screen", "password away private leave", "Press the logo key and L, or click Lock in Programs. Your windows stay open, and your password brings them back.", &[("Lock now", "Lock")]),
    topic("Change my password", "login security", "Open the password page: it asks for the one you have now, then twice for the new one. While you type, nothing is shown; that is normal.", &[("Change the password", "Settings:Password")]),
    topic("Keep Megabyte up to date", "update upgrade version new security", "A note tells you when there is something new. Updates keep your files and settings, and the last one can be undone.", &[("Look for updates", "Settings:Update")]),
    topic("Stop a program that hangs", "frozen stuck crash slow busy not answer", "Close its window with the cross. If that does not help, wait some seconds and look in the System Monitor what keeps the computer busy.\n\nStarting the computer again solves many riddles.", &[("System Monitor", "mb:monitor")]),
    topic("Connect headphones, a mouse or a keyboard", "bluetooth wireless pair speaker", "With a cable, just plug them in. Wireless ones: switch them on so that they can be found (often by holding a button until a light blinks), then choose them under Bluetooth.", &[("Bluetooth", "Settings:Bluetooth")]),
    topic("Share the computer with somebody", "user account family child guest", "Everybody can have a name and password of their own, with their own files, wallpaper and settings. Add people under Users.", &[("Users", "Settings:Users")]),
    topic("Keep a copy of my files", "backup safe save usb disk lost", "Backup keeps an encrypted copy on a USB stick, another computer or a network drive, and brings back any file from it.\n\nDo it now and then: every disk breaks one day.", &[("Open Backup", "Backup")]),
    topic("Rest my eyes in the evening", "night light blue warm sleep tired", "Night light makes the screen warmer and takes out blue light. Switch it on in the panel near the clock, or let it come by itself every evening in Looks, under Desktop.", &[("Open Looks", "mb:looks")]),
    topic("Work faster with keys", "keyboard shortcut super keys hotkeys", "Logo key: Programs, then type\nCtrl+Space: find anything\nAlt+Tab: the next window\nAlt+F4: close the window\nLogo+Left, Right: fill half the screen\nLogo+Up: as large as the screen\nLogo+D: show the desktop\nLogo+E: Files     Logo+L: lock\nLogo+1 to 4: another desktop\nLogo+V: what you copied earlier\nPrint: a picture of the screen (with Shift: a part)\nF1: this help", &[]),
    topic("Paste something I copied earlier", "clipboard history older copied again", "Press the logo key and V. The last 30 things you copied are there, the newest first, also pictures of the screen. Choose one with the arrow keys and Enter, or click it: it goes where you are typing.\n\nDelete forgets one, \"Forget all\" everything. When you log out it is all gone; it is never saved. Passwords from password managers are not kept.\n\nDesktop and windows in Settings switches it off.", &[("Desktop and windows", "Settings:Desk")]),
    topic("What is the Terminal?", "command line text shell", "There you tell the computer what to do in words instead of clicks. You never need it, but many people like it. Do not type commands there that somebody you do not know tells you to.", &[("Open the Terminal", "Terminal")]),
    topic("Make a list of things to do", "todo task shopping remember checklist", "Open To Do, type something and press Enter. A click on it ticks it off; it moves to the end and stays readable.\n\nMake as many lists as you like with \"New list\": shopping, a trip, a party. A right click on a list removes what is done.", &[("Open To Do", "mb:todo")]),
    topic("Put a note on the desktop", "sticky memo remember reminder yellow", "Right-click the empty desktop and choose \"New sticky note\". Type; it is kept by itself.\n\nThe dots at its bottom are colours, the bin throws it away. Your notes are there again after the next login.", &[("New sticky note", "mb:sticky")]),
    topic("Keep a diary", "journal day write mood memory", "The Journal has a page for every day. Write what happened, and click a face for how the day was. \"Before\" goes back through the days.\n\nEach day is a text file in Documents, Journal: they are yours, and any program can read them.", &[("Open the Journal", "mb:journal")]),
    topic("See what the weather will be", "rain sun forecast temperature umbrella", "Open Weather. It guesses where you are from your Internet address; \"+ Add a place\" adds other towns.\n\nThe line shows the next hours, the blue bars how likely rain is. Click a day at the bottom to see that day.\n\nWeather can also stand on the desktop, together with the news.", &[("Open Weather", "mb:weather"), ("On the desktop", "Settings:Tiles")]),
    topic("Remember appointments and birthdays", "calendar date event reminder agenda", "Open the Calendar, click the day and then the plus. Give it a time, or none for the whole day.\n\nA click on the clock in the dock shows the month, too.", &[("Open the Calendar", "mb:calendar")]),
    topic("Turn cups into litres, or miles into kilometres", "convert units measure inches feet celsius fahrenheit pounds", "The Converter knows lengths, weights, temperatures, kitchen measures and more. Type the number, click what you have, and read the others.\n\nFor sums, just type them into Programs: 12*7 shows 84.", &[("Open the Converter", "mb:convert")]),
    topic("Know what time it is far away", "world clock zone abroad call country", "World Clock shows the time in the places you choose, dark where it is night. A quick look before you call somebody saves a friendship.", &[("Open World Clock", "mb:world")]),
    topic("Learn words with cards", "flashcards vocabulary study exam school language", "Flashcards shows the front of a card; think of the answer, turn it over, and say whether you knew it. What you did not know comes again soon.\n\nMake a pile of your own with \"New pile\".", &[("Open Flashcards", "mb:cards")]),
    topic("Record my voice", "microphone memo dictate audio sound", "Open the Recorder and click the red button; click again to stop. Your recordings are in Music, Recordings.\n\nIf nothing is heard, look in Sound whether the microphone is turned up.", &[("Open the Recorder", "mb:recorder"), ("Open Sound", "mb:sound")]),
    topic("Play the piano", "music instrument song keyboard notes", "Click the keys, or use the keyboard: A S D F G H J K are the white ones. Choose a song at the top and a dot shows which key comes next.", &[("Open the Piano", "mb:piano")]),
    topic("Feel taps and buzzes on the trackpad", "haptics buzz vibrate force touch click strength trackpad", "On a Mac the trackpad can knock, tap and buzz. Settings > Haptics makes its click lighter or firmer, and lets you feel messages and mistakes. The program Haptics plays patterns; write your own like this: tap, wait 100, buzz 300 60, 3x[tap, wait 80].", &[("Open Haptics", "mb:haptics"), ("Settings", "Settings:Haptics")]),
    topic("Calm down for a minute", "breathe relax stress sleep meditation", "Breathe shows a ring that grows and shrinks. Breathe in while it grows and out while it gets smaller. \"Sleep\" has long breaths out, for the evening.", &[("Open Breathe", "mb:breathe")]),
    topic("Play games", "solitaire chess mines fun", "There are many under Games: Solitaire, Mines, Chess, Sudoku, Pairs, Bricks, Picture Puzzle and more. Get Programs has others.\n\nIn most of them N begins a new game.", &[("Solitaire", "mb:solitaire"), ("Get Programs", "mb:shop")]),
    topic("Draw a picture", "paint art colour pixel", "Pixel Paint draws with large pixels: choose a tool and a colour and draw. Your pictures are saved in the folder Pictures.\n\nFor photos, GIMP is in Get Programs; for children, Tux Paint.", &[("Open Pixel Paint", "mb:paint"), ("Get Programs", "mb:shop")]),
    topic("Put my photo on the desktop", "wallpaper background own picture", "Open the photo in the Picture Viewer and press \"As wallpaper\". To go back to one of the scenes, open Wallpaper.\n\nYour photos can also be the screen saver: choose \"Your photos\" there.", &[("Open the Picture Viewer", "mb:view"), ("Screen saver", "Settings:Saver")]),
    topic("Copy photos from a camera or phone", "import cable android card transfer", "Take the memory card out of the camera, put it into the computer and open Files: it is on the left. Copy the photos into Pictures.\n\nFrom a phone it is easiest with From My Phone.", &[("Open Files", "mb:files")]),
    topic("Make a folder and tidy up", "new directory organise sort files move", "In Files, press \"New folder\" and give it a name. Mark a file, choose Cut with the right mouse button, open the folder and choose Paste.\n\nOn the desktop you can drag files onto a folder, or onto the trash.", &[("Open Files", "mb:files")]),
    topic("Give a file another name", "rename change title", "Click it in Files, press F2 and type the new name. The part after the last dot (such as .jpg) says what kind of file it is: leave that as it is.", &[("Open Files", "mb:files")]),
    topic("Open a file with another program", "open with choose application", "Right-click the file and choose \"Open with…\". You then see a list of programs that may fit.", &[("Open Files", "mb:files")]),
    topic("Find what I downloaded", "download browser save where folder", "Everything the Browser downloads is in the folder Downloads. It is on the left in Files, and the newest are in Programs under Recent files.", &[("Open Files", "mb:files")]),
    topic("Use the mouse with the left hand", "left-handed buttons swap", "In Mouse and touchpad, switch on \"Left-handed\": the two buttons change places at once.", &[("Mouse and touchpad", "Settings:Mouse")]),
    topic("Click twice fast enough", "double click slow mouse open", "Give yourself more time for the second click, or open what is on the desktop with one click. Both are in Mouse and touchpad.", &[("Mouse and touchpad", "Settings:Mouse")]),
    topic("Change how the page scrolls", "wheel touchpad natural direction phone", "In Mouse and touchpad, \"Scroll like on a phone\" turns the direction round, and \"Scrolling\" sets how far one turn goes.", &[("Mouse and touchpad", "Settings:Mouse")]),
    topic("Type letters that are not on my keyboard", "accent umlaut special sign euro emoji character", "The Character Map has them all: click one and it is copied; Ctrl+V puts it where you type.\n\nIf the letters on the keys do not match what appears, choose your language under Keyboard.", &[("Character Map", "mb:chars"), ("Keyboard", "Settings:Keyboard")]),
    topic("Stop the messages in the corner", "notifications quiet disturb notes silent", "Switch on \"Do not disturb\" in Messages and tips. An empty battery is still told.\n\nThere you also choose how long notes stay.", &[("Messages and tips", "Settings:Notes")]),
    topic("Other sounds, or none", "sounds sound noise beep quiet mute start shutdown bells", "Settings, Sounds: choose what the desktop sounds like (bells, wood, glass, a harp, an old computer, space), how loud, and what makes a sound at all. The first switch turns all of them off.\n\nMusic and films are not meant: those have the volume in the corner of the dock.", &[("Sounds", "Settings:Sounds")]),
    topic("Put a program or a file on the desktop", "shortcut shortcuts link icon desktop launcher", "Programs: open Programs, press the right mouse button on one and choose \"Put on the desktop\".\n\nFiles and folders: in Files, press the right mouse button on it and choose \"Shortcut on the desktop\". A small arrow shows that the file itself lies elsewhere: throwing the shortcut away does not touch it.", &[("Files", "mb:files")]),
    topic("Try new versions early", "channel test beta update branch experimental risk", "Updates in Settings has \"Channel\". Normal is what most people have. Test versions bring the newest things first, and their mistakes: that is at your own risk, so make a backup before.\n\nYou can always go back to normal there. If a version does not start at all, the menu at the start of the computer has \"Undo the last update\".", &[("Updates", "Settings:Update")]),
    topic("Use the desktop without an X server (noX), or with it again", "nox x11 xorg server memory slow old computer switch edition", "X server in Settings switches between the two, for everybody on this computer. Then log out and in again.\n\nWith X, the Browser, office and other large programs draw straight on the screen and are fast. Without it, the desktop needs less memory and does not depend on X; those programs still open in windows, but more slowly.\n\nNothing is installed or removed by it, so you can go back at any time.", &[("X server", "Settings:XServer")]),
    topic("Log in with my company or school account", "active directory domain work office windows server join", "Company network in Settings joins a domain (Active Directory). You need its name and the user name and password of somebody who may add computers to it; ask the people who look after the network.\n\nThen everybody from there can log in with their own name and password, and gets a home folder of their own. After the first time that works without a connection, too.", &[("Company network", "Settings:Domain")]),
    topic("Let other computers use my files", "share folder network samba windows mac smb nas server", "In Files, press the right mouse button on a folder and choose \"Share in the network…\", or open Shared Folders.\n\nYou choose who may open it (whoever knows your name and a password, or everybody in your network) and whether they may change something. Then you see what to type on the other computer.\n\nOnly computers in the same network can reach it, not the Internet.\n\nThe other way round, folders of other computers are in Network Folders.", &[("Shared Folders", "Share"), ("Network Folders", "Network")]),
    topic("Switch between light and dark, or make the picture sharper", "dark light mode night day theme bright pixels full resolution hd sharp blurry wallpaper", "Click the bars near the clock: \"Dark\" and \"Full resolution\" are buttons there.\n\nFull resolution paints the wallpaper in all the dots your screen has; without it, it is made of large pixels.\n\nLooks has both as well: under Colours you can also leave each look as it is, light or dark.", &[("Looks", "mb:looks")]),
    topic("Read the news", "newspaper articles headlines rss feed blog sites", "Open News. On the left is what the sites you follow have to say, the newest first; click something and the whole article is on the right.\n\n\"+ Add\" follows another site: choose one, or type its address. Blogs and video channels work, too. The first button shows one site alone, and there you also stop following it.\n\nSome sites show whole articles only to people who pay; then \"Open in the Browser\" helps if you have an account there.", &[("Open News", "mb:news")]),
    topic("Listen to podcasts", "podcast radio episode stream talk show download", "Open Podcasts, type a name or subject and press Find. \"+ Follow\" keeps a podcast on the left.\n\nThe round button plays an episode at once, from the Internet. \"Download\" keeps it for a journey. It remembers where you stopped, and \"1×\" makes people talk faster.\n\nThe address of a video channel works as well: then you hear its videos.", &[("Open Podcasts", "mb:podcasts")]),
    topic("Show my screen on a television", "miracast wireless display tv projector beamer cast mirror presentation screen share", "Open Wireless Screen. On the television or projector, open the page for wireless pictures; it is often called Screen Mirroring, Screen Share or Miracast. Then its name appears in the list: choose it and press \"Show my screen there\".\n\nThat goes over Wi-Fi, without a router. Computers with Windows can show it, too, in their program for wireless displays, also through the home network.\n\nIf it stutters, go closer to the television, or leave \"Sharper\" off. Films from shops may stay black there.", &[("Open Wireless Screen", "mb:cast")]),
    topic("See my telephone's screen here", "miracast android smart view cast mirror phone tablet wireless display windows", "Open Wireless Screen, press \"Show another one here\" and then \"Wait for a screen\". On the telephone, choose \"Cast\" or \"Smart View\" in the quick settings, and there the name of this computer. You are asked here before anything is shown.\n\nThe telephone needs Miracast: many with Android have it, iPhones do not. On Windows, press the Windows key and K.\n\nFor photos alone, From My Phone is easier.", &[("Open Wireless Screen", "mb:cast"), ("From My Phone", "mb:phone")]),
    topic("Use another computer from here", "rdp remote desktop windows work office far away ssh server terminal", "Open Remote Computer, type the name or address of the computer, your user name and password there, and press Connect. Its screen is then a window here.\n\nWindows needs Remote Desktop switched on in its settings; Windows Home does not have it. On Linux it is the program xrdp. A computer at work can mostly be reached only through the company's VPN.\n\nYour password is not saved. If Megabyte says that a computer is not the one it was, believe it until somebody explains why.", &[("Open Remote Computer", "mb:remote")]),
    topic("Use another desktop, such as Xfce or KDE", "desktop environment de session xfce kde plasma gnome mate cinnamon icewm switch change apt", "Install it with APT, for example in the Terminal: sudo apt install xfce4\n\nThen open Other desktops in Settings and choose it: once, or from now on. Your files are the same everywhere.\n\nIn the menu of the other desktop is \"Back to Megabyte\". If a desktop does not start, Megabyte comes back by itself.\n\nSome bring a login screen of their own along. You can switch that off on the same page.", &[("Other desktops", "Settings:Session")]),
    topic("Make windows and the dock see-through", "glass transparent transparency blur frosted 3d effect clear opacity", "Glass in Settings. Choose whether only the dock, menus and messages are of glass, or windows as well.\n\nThen move the sliders: how clear it is, how thick (the 3D effect) and how frosted. You see it at once.\n\nBehind text it becomes less clear by itself where that is needed to read it. If windows move slowly with it, choose \"Dock and menus\" or \"Off\".", &[("Glass", "Settings:Glass")]),
    topic("Make games and 3D faster, or fix the picture", "graphics card driver gpu nvidia geforce radeon amd intel slow flicker black screen opengl vulkan", "Graphics in Settings shows your graphics card and its driver.\n\nThe version of Megabyte with graphics drivers has NVIDIA's own driver as well as the free one, and chooses by the card when the computer starts. You can choose, too.\n\nIf the picture stays black after that, start again and take \"free graphics driver\" in the boot menu. If nothing else helps, \"safe graphics\" on the stick works with nearly every card, but slowly.", &[("Graphics", "Settings:Graphics")]),
    topic("Play a CD or DVD", "music film disc dvd cd drive eject audio", "Put it in. Music on a CD plays in the program Music, films play in a window, and everything else opens in Files.\n\nTo get it out, right-click its picture on the desktop and choose \"Take out\". Many bought films are locked; they need a program that Debian does not include.\n\nSticks and discs in Settings: whether discs play by themselves.", &[("Sticks and discs", "Settings:Plugged")]),
    topic("Sounds to relax or fall asleep by", "calm rain sea fire noise sleep relax white noise nature", "The program Calm mixes rain, the sea, a fire, a brook, birds and more. Move the sliders, or take a ready mixture. It can stop by itself after a while.", &[("Calm", "mb:calm")]),
    topic("Switch between German and English", "language german deutsch english sprache sprachen englisch translate", "Settings, Language: English or Deutsch. The desktop changes at once; programs such as the Browser speak it from the next time they start.\n\nSetup asks on its first page, and a computer installed in German starts in German.", &[("Language", "Settings:Language")]),
    topic("Show the clock with am and pm", "time 12 24 hours format week sunday", "Clock and calendar has 12 or 24 hours, seconds, and on which day your week begins.", &[("Clock and calendar", "Settings:Clock")]),
    topic("Set the date and time", "clock wrong timezone zone summer", "With the Internet the clock sets itself; only the time zone has to be right.", &[("Date and time", "Settings:Date")]),
    topic("Make the screen brighter or darker", "brightness laptop light dim", "On a laptop, use the keys with the little suns, or Brightness in Settings. On a computer with a monitor of its own, use the monitor's buttons.", &[("Settings", "mb:settings")]),
    topic("Save the battery", "laptop power charge empty", "Make the screen darker, close what you do not need, and switch Bluetooth off if you do not use it. Battery shows how much is left.", &[("Battery", "Battery")]),
    topic("Have several desktops", "workspace spaces room organise", "The four squares near the clock are four desktops. Click one to go there; each has windows of its own. One for work and one for fun keeps your head clear.\n\nA window goes to another one with a right click on its title.", &[]),
    topic("Put a program into the dock", "pin favourite keep quick start", "Open it, right-click its picture in the dock and choose \"Keep in the dock\". \"Take out of the dock\" is there, too.", &[("Dock", "Settings:Dock")]),
    topic("Fill in a PDF or read one", "document form adobe acrobat file", "The Browser shows PDF files: open the file with it. To write into them, get Xournal++; for reading many of them, Document Viewer.", &[("Get Programs", "mb:shop"), ("Browser", "mb:browser")]),
    topic("Scan a letter", "scanner paper document copy", "Get the program Document Scanner, switch your scanner on and press Scan. Save the page as a PDF.", &[("Get Programs", "mb:shop")]),
    topic("Open a file from Word or Excel", "microsoft docx xlsx office document", "The Editor opens simple DOCX files and the Spreadsheet opens XLSX. For everything in them to look right, get LibreOffice: it is free, too.", &[("Get Programs", "mb:shop"), ("Open the Spreadsheet", "mb:sheet")]),
    topic("Know whether a message is a trick", "scam phishing fraud virus fake safe", "Nobody honest asks for your password by email or phone, and nobody calls you because of \"a problem with your computer\". Do not click links in messages that rush you; type the address yourself.\n\nWhen something feels wrong, wait and ask somebody you know.", &[]),
    topic("Choose a good password", "secure safe strong login account", "Three or four words that have nothing to do with each other are easy to remember and hard to guess. Use another one for your email than anywhere else: whoever has your email can get at the rest.", &[("Change the password", "Settings:Password")]),
    topic("Do something when the Internet is gone", "offline connection broken no web router", "Look at the bars near the clock. Then switch the router off for ten seconds and on again, and wait two minutes; that helps surprisingly often.\n\nNetwork in Settings tests the connection step by step.", &[("Network", "Settings:Network"), ("Wi-Fi", "Settings:Wi-Fi")]),
    topic("Free some room on the disk", "full space storage clean delete", "Empty the trash, and look into Downloads for large things you do not need any more. Films are the largest, then photos.", &[("Open the Trash", "mb:trash"), ("Open Files", "mb:files")]),
    topic("Start afresh with the settings", "reset default broken mess", "\"Start afresh\" puts colours, dock, mouse and everything else about the desktop back to how it was at first. Your files are not touched.", &[("Start afresh", "Settings:Reset")]),
    topic("What do these words mean?", "glossary file folder browser desktop icon window app explain", "Browser: the program that shows web pages.\nDesktop: what you see when no window is open.\nDock: the strip with the programs.\nDownload: to fetch something from the Internet.\nFile: a letter, a photo, a song.\nFolder: a drawer for files.\nIcon: a small picture you click.\nMenu: a list of things to do.\nUpload: to send something to the Internet.\nWindow: the frame a program lives in.", &[]),
    topic("Have an animal on the desktop", "pet cat dog penguin rabbit fox duck hedgehog turtle", "Choose a cat, a dog, a penguin, a rabbit, a fox, a duck, a hedgehog or a turtle in Desktop pet, give it a coat and a name, and it lives at the bottom of your screen.\n\nClick it to stroke it. A right click gives it a treat, plays ball, or asks it for a tip.\n\nNow and then it puts up a ladder and climbs onto a window or into the dock. Move the window, and it comes along; close it, and it lands on its feet. Who wants it to stay on the ground switches Climbs on windows off.", &[("Desktop pet", "Settings:Pet")]),
    topic("Get back an earlier version of a file", "undo old version overwritten changed restore history rewind before", "Megabyte keeps versions of what is in Documents, Desktop and Pictures by itself, every hour in which something changed.\n\nOpen Rewind and pull the slider to the left: the folder shows how it was then. What is gone today is marked red, what has changed since is marked yellow. Choose a file and press \"Bring it back\". Nothing you have now is ever overwritten.\n\nIn Files, a right click on a file has \"Earlier versions…\". Files above 25 MB are not kept; Backup has those.", &[("Open Rewind", "mb:rewind"), ("Backup", "Backup")]),
    topic("Get photos from my phone", "mobile iphone android transfer picture cable qr send", "Phone and computer have to be in the same Wi-Fi.\n\nOpen From My Phone and point the camera of your phone at the pattern. A page opens on the phone; choose photos or files there, and they come straight to this computer. No app, no account, and nothing goes over the Internet.\n\nThe page works only while the window is open. \"Send to the phone\" goes the other way.", &[("From My Phone", "mb:phone")]),
    topic("Make a game of my own", "create build level editor platform jump draw character", "Build a Game has three pages. In Build, choose a block at the left and put it into the picture; the right button takes it away. In Hero, draw who runs through your game, or begin with one of the animals. Then press Play.\n\nArrow keys run, the space bar or the up arrow jumps. A game can have up to eight rooms, and it is a small file in Documents, Games, that you can send to friends.", &[("Build a Game", "mb:maker")]),
    topic("Let my pet visit somebody", "network friend message send file another computer", "Two Megabyte computers in the same network, for example at home: on both of them, switch on Visits in Desktop pet.\n\nThen a right click on your pet has \"Visit somebody…\". Write what it should say, give it a file if you like, and it walks off your screen and onto the other one. It comes back by itself and tells you how it was.\n\nWhat a guest brings is only kept when you take it.", &[("Visit somebody", "mb:visit"), ("Desktop pet", "Settings:Pet")]),
    topic("Have a wallpaper that follows the weather", "living valley snow rain season sun moon day night animated", "Choose \"Living valley\" among the wallpapers. The sun rises there when it rises outside, the moon has its phase, and the trees change with the seasons. It rains or snows when it does where you are.\n\nIn the snow, look at your windows after a while, and at your pet's feet. In Settings, Desktop and windows, you can choose the weather yourself.", &[("Wallpaper", "Settings:Wallpaper"), ("Desktop and windows", "Settings:Desk")]),
    topic("See what a program is doing", "inside memory processor files open network slow busy process", "Press the logo key and I. Every window shows which program it is, how much memory it takes, how busy it is, which files it has open, and whether it talks to the network.\n\nHold the keys to look only for a moment. Any key or a click puts it away.\n\nSystem Monitor shows the whole computer over time.", &[("System Monitor", "mb:monitor")]),
    topic("Change my picture", "profile avatar photo face user account image", "In Your picture, choose one of the ready-made ones, draw one yourself on the grid, or use a photo from your computer.\n\nIt is shown when the screen is locked, and in Programs.", &[("Your picture", "Settings:Face")]),
];

/// The chapters of Help.
pub const CHAPTERS: &[(&str, &[&str])] = &[
    ("First steps", &["Find my way around", "What do these words mean?", "Move windows and make them larger", "Find a window that is gone", "Copy and paste", "Paste something I copied earlier", "Work faster with keys", "Put a program into the dock", "Put a program or a file on the desktop", "Have several desktops", "Turn the computer off", "Lock the screen"]),
    ("On the Internet", &["Go on the Internet", "Connect to Wi-Fi", "Send an email", "Use another computer from here", "Show my screen on a television", "See my telephone's screen here", "Find what I downloaded", "Do something when the Internet is gone", "Know whether a message is a trick", "Choose a good password"]),
    ("Files", &["Find a file again", "Make a folder and tidy up", "Give a file another name", "Open a file with another program", "Get back something I threw away", "Get back an earlier version of a file", "Use a USB stick", "Play a CD or DVD", "Let other computers use my files", "Copy photos from a camera or phone", "Get photos from my phone", "Keep a copy of my files", "Free some room on the disk"]),
    ("Writing and paper", &["Write a letter", "Print something", "Scan a letter", "Fill in a PDF or read one", "Open a file from Word or Excel", "Type letters that are not on my keyboard"]),
    ("Every day", &["Make a list of things to do", "Put a note on the desktop", "Keep a diary", "Remember appointments and birthdays", "See what the weather will be", "Read the news", "Know what time it is far away", "Turn cups into litres, or miles into kilometres", "Learn words with cards"]),
    ("Pictures, music and fun", &["Look at my photos", "Listen to music", "Listen to podcasts", "Watch a video", "Draw a picture", "Record my voice", "Play the piano", "Play games", "Make a game of my own", "Take a picture of the screen", "Calm down for a minute", "Sounds to relax or fall asleep by"]),
    ("Make it yours", &["Switch between German and English", "Change the colours and wallpaper", "Make windows and the dock see-through", "Switch between light and dark, or make the picture sharper", "Put my photo on the desktop", "Change my picture", "Have an animal on the desktop", "Let my pet visit somebody", "Have a wallpaper that follows the weather", "Make everything larger", "Make the screen brighter or darker", "Rest my eyes in the evening", "Make it louder or quieter", "Other sounds, or none", "Stop the messages in the corner", "Show the clock with am and pm", "Set the date and time", "Use the mouse with the left hand", "Click twice fast enough", "Feel taps and buzzes on the trackpad", "Change how the page scrolls", "Get more programs"]),
    ("The computer itself", &["Keep Megabyte up to date", "Try new versions early", "Use the desktop without an X server (noX), or with it again", "Use another desktop, such as Xfce or KDE", "Make games and 3D faster, or fix the picture", "Connect headphones, a mouse or a keyboard", "Share the computer with somebody", "Log in with my company or school account", "Change my password", "Save the battery", "Stop a program that hangs", "See what a program is doing", "Start afresh with the settings", "What is the Terminal?"]),
];

/// All topics in the order of the chapters: a chapter's name, or a topic.
fn contents() -> &'static [Result<usize, &'static str>] {
    static ALL: std::sync::OnceLock<Vec<Result<usize, &'static str>>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| CHAPTERS.iter().flat_map(|(n, v)| std::iter::once(Err(*n)).chain(v.iter().filter_map(|t| TOPICS.iter().position(|x| x.title == *t)).map(Ok))).collect())
}

/// For the first login of a day: what to say, a button, what it starts.
pub const TIPS_OF_THE_DAY: &[(&str, &str, &str)] = &[
    ("Type a sum into Programs, such as 12*7, and it is worked out at once.", "Open Programs", "mb:calc"),
    ("There is a wallpaper that follows the day, the season and the weather outside.", "Choose it", "Settings:Wallpaper"),
    ("Logo key and I shows what is behind every window.", "Open Help", "mb:help"),
    ("Rewind shows your files as they were an hour, a day or a month ago.", "Open Rewind", "mb:rewind"),
    ("Photos from your phone come here without an app: point its camera at the pattern.", "From My Phone", "mb:phone"),
    ("You can build a game of your own, and draw who runs through it.", "Build a Game", "mb:maker"),
    ("To Do keeps your lists: shopping, a trip, or what you want to tell somebody.", "Open To Do", "mb:todo"),
    ("Screen savers are in 3D here. Have you seen the aquarium?", "Have a look", "Settings:Saver"),
    ("Drag a window to the edge of the screen and it fills that half.", "Show me how", "Help:13"),
    ("The Journal has a page for every day. Today is a good one to begin with.", "Open the Journal", "mb:journal"),
    ("Something thrown away by mistake? The trash gives it back.", "Open the Trash", "mb:trash"),
    ("There are twelve looks, from Dusk to Candy. Which one is yours?", "Choose one", "Settings:Looks"),
    ("Tired in the evening? Night light takes the blue out of the screen.", "Night light", "Settings:Night"),
    ("The Piano shows you which keys to press for \"Twinkle, twinkle\".", "Play", "mb:piano"),
    ("Your wallpaper can change by itself, every day or every hour.", "Set it up", "Settings:Desk"),
    ("Ctrl+Space finds any file, even by a word that is in it.", "Open Find", "mb:find"),
    ("A minute of quiet breathing does wonders.", "Breathe", "mb:breathe"),
    ("News shows whole articles, from the sites you choose.", "Read the news", "mb:news"),
    ("There is a podcast about nearly everything.", "Find one", "mb:podcasts"),
    ("Tux Paint, GCompris, LibreOffice: more than 170 programs are waiting, all free.", "Get Programs", "mb:shop"),
    ("A penguin, a fox, a hedgehog? An animal could live on your desktop.", "Choose one", "Settings:Pet"),
    ("You can draw your own picture for the lock screen.", "Draw it", "Settings:Face"),
    ("World Clock shows whether your friends abroad are awake.", "Open it", "mb:world"),
    ("Learn ten words a day with Flashcards.", "Open Flashcards", "mb:cards"),
];

/// The first time a program is opened: which one, a word about it, more in Help.
pub const HINTS_FOR: &[(&str, &str, &str)] = &[
    ("mb:files", "Double-click opens a folder or a file; a right click shows everything else you can do with it.", "Make a folder and tidy up"),
    ("mb:rewind", "Pull the slider to the left, and the folder shows how it was then.", "Get back an earlier version of a file"),
    ("mb:phone", "Point the camera of your phone at the pattern. Phone and computer have to be in the same Wi-Fi.", "Get photos from my phone"),
    ("mb:maker", "Choose a block at the left and put it into the picture. Then press Play.", "Make a game of my own"),
    ("mb:browser", "The first start takes a moment. Type an address, or simply what you are looking for, at the top.", "Go on the Internet"),
    ("mb:edit", "Just start typing. Ctrl+S saves what you wrote.", "Write a letter"),
    ("mb:view", "The arrow keys go from picture to picture. \"As wallpaper\" puts one on your desktop.", "Look at my photos"),
    ("mb:music", "Songs in your folder Music appear here by themselves.", "Listen to music"),
    ("mb:news", "Click something on the left: the whole article is on the right.", "Read the news"),
    ("mb:podcasts", "Type a name or a subject, then follow what you like.", "Listen to podcasts"),
    ("mb:paint", "Choose a colour below and draw. A mistake? Ctrl+Z takes it back.", "Draw a picture"),
    ("mb:shop", "Click Get next to something you like. It asks for your password: it is the one you log in with.", "Get more programs"),
    ("mb:calendar", "Click a day, then the plus, to write something down for it.", "Remember appointments and birthdays"),
    ("mb:mail", "It works with your own address. Some providers want an app password.", "Send an email"),
    ("mb:sheet", "Click a square and type. =A1+B1 adds two of them up.", "Open a file from Word or Excel"),
    ("mb:trash", "Choose something and press \"Put back\": it goes where it came from.", "Get back something I threw away"),
    ("mb:monitor", "What stands at the top keeps the computer busiest.", "Stop a program that hangs"),
];

/// "Good morning" and so on, by the clock.
pub fn greeting() -> &'static str {
    match sys::now().hour { 5..=10 => "Good morning", 11..=17 => "Hello", 18..=21 => "Good evening", _ => "Still awake?" }
}
/// The name of who is here: their first name, or else the one they log in with.
pub fn first_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let user = std::env::var("USER").unwrap_or_default();
        let t = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let full = t.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f.len() > 4 && f[0] == user && !user.is_empty()).map(|f| f[4].split([',', ' ']).next().unwrap_or("").to_string());
        let name = full.filter(|n| !n.is_empty()).unwrap_or(user);
        // (the live system's user is nobody in particular)
        if matches!(name.to_lowercase().as_str(), "user" | "kilobyte" | "megabyte" | "live") {
            return String::new();
        }
        let mut c = name.chars();
        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    })
    .clone()
}
pub fn hello() -> String {
    let n = first_name();
    if n.is_empty() { greeting().to_string() } else { format!("{}, {}", greeting().trim_end_matches('?'), n) }
}

/// The topics for what is typed, best first.
pub fn topics(q: &str) -> Vec<usize> {
    let q = q.to_lowercase();
    let words: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !["how", "do", "to", "the", "my", "is", "can", "what", "an", "it"].contains(w)).collect();
    if words.is_empty() {
        return (0..TOPICS.len()).collect();
    }
    let mut v: Vec<(usize, usize)> = TOPICS
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let has = |s: &str, w: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w));
            // (in German: its German words count, too)
            let both = |s: &str| if crate::words::german() { format!("{} {}", s, crate::words::tr(s)) } else { s.to_string() };
            let (title, text) = (both(t.title), both(t.text));
            let rank = words.iter().map(|w| if has(&title, w) { Some(0) } else if has(t.words, w) { Some(1) } else if has(&text, w) { Some(3) } else { None }).sum::<Option<usize>>()?;
            Some((rank, i))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, i)| i).collect()
}

/// The topic for a program one is in.
pub fn topic_for(app: &str) -> usize {
    TOPICS.iter().position(|t| t.go.first().is_some_and(|g| g.1 == app)).unwrap_or(0)
}

// --- Help ------------------------------------------------------------------------------------
pub struct Help {
    field: Field,
    at: usize,
    top: i32,
    rows: i32,
    asks: Vec<Ask>,
}
const HELP_W: i32 = 262;

impl Help {
    pub fn new(path: Option<&Path>) -> Help {
        let mut h = Help { field: Field::default(), at: 0, top: 0, rows: 1, asks: vec![] };
        if let Some(p) = path {
            h.open(p);
        }
        h
    }
    /// What the list at the left has: all chapters, or what fits what is typed.
    fn list(&self) -> Vec<Result<usize, &'static str>> {
        if self.field.text.is_empty() { contents().to_vec() } else { topics(&self.field.get()).into_iter().map(Ok).collect() }
    }
    fn go(i: i32, n: i32, r: Rect) -> Rect {
        Rect::new(r.x + HELP_W + 26, r.bottom() - 44 - (n - 1 - i) * 36, (r.w - HELP_W - 50).min(260), 30)
    }
}

impl Native for Help {
    fn title(&self) -> String {
        "Help".into()
    }
    fn size(&self) -> (i32, i32) {
        (720, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text(r.x + 14, r.y + 12, "How do I…", l.accent);
        self.field.draw(c, Rect::new(r.x + 12, r.y + 34, HELP_W - 10, 30), l, true);
        if self.field.text.is_empty() {
            c.text(r.x + 26, r.y + 41, "Type what you want to do", l.dim);
        }
        let b = Rect::new(r.x + 12, r.y + 72, HELP_W - 10, r.h - 84);
        well(c, b, l);
        let b = b.inset(4);
        let v = self.list();
        self.rows = (b.h / 26).max(1);
        self.top = self.top.clamp(0, (v.len() as i32 - self.rows).max(0));
        let old = c.push_clip(b);
        for (k, i) in v.iter().enumerate().skip(self.top as usize).take(self.rows as usize + 1) {
            let q = Rect::new(b.x, b.y + (k as i32 - self.top) * 26, b.w - 9, 26);
            let i = match i {
                Ok(i) => i,
                Err(name) => {
                    c.text_fit(q.x + 6, q.y + 7, q.w - 10, name, l.accent);
                    continue;
                }
            };
            let on = *i == self.at;
            if on {
                c.chip(q, l.accent);
            }
            c.text_fit(q.x + 8, q.y + 5, q.w - 12, TOPICS[*i].title, if on { l.on_accent } else { l.text });
        }
        if v.is_empty() {
            c.text_center(Rect::new(b.x, b.y + 20, b.w, 18), "Nothing about that, sorry", l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 7, b.y, 7, b.h), self.top, self.rows, v.len() as i32, l);
        let t = &TOPICS[self.at];
        let x = r.x + HELP_W + 26;
        let icon = t.go.first().map_or("mb:help", |g| g.1);
        icons::draw(c, x, r.y + 20, 3, icon, "", "");
        let lines = wrap(t.title, (r.w - HELP_W - 110).max(60) / 2);
        for (i, s) in lines.iter().take(2).enumerate() {
            c.text_big(x + 62, r.y + if lines.len() > 1 { 12 } else { 28 } + 32 * i as i32, s, l.text, 2);
        }
        c.fill(Rect::new(x, r.y + 82, r.w - HELP_W - 50, 2), l.accent);
        for (i, s) in wrap(t.text, r.w - HELP_W - 50).iter().enumerate() {
            let y = r.y + 98 + 18 * i as i32;
            if y < r.bottom() - 60 {
                c.text(x, y, s, l.text);
            }
        }
        let n = t.go.len() as i32;
        for (i, (label, _)) in t.go.iter().enumerate() {
            button(c, Help::go(i as i32, n, r), label, l, i == 0);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        let v = self.list();
        let i = v.iter().position(|t| *t == Ok(self.at)).unwrap_or(0) as i32;
        let to = match k.sym {
            Sym::Up => i - 1,
            Sym::Down | Sym::Tab => i + 1,
            Sym::PageUp => i - self.rows,
            Sym::PageDown => i + self.rows,
            Sym::Enter => {
                if let Some(g) = TOPICS[self.at].go.first() {
                    self.asks.push(Ask::Start(g.1.into()));
                }
                return true;
            }
            Sym::Esc => {
                self.asks.push(Ask::Close);
                return true;
            }
            _ => {
                let used = self.field.key(k);
                if let Some(i) = topics(&self.field.get()).first().filter(|_| used && matches!(k.sym, Sym::Char(_) | Sym::Backspace)) {
                    (self.at, self.top) = (*i, 0);
                }
                return used;
            }
        };
        let mut to = to.clamp(0, (v.len() as i32 - 1).max(0));
        // (over the names of the chapters)
        while matches!(v.get(to as usize), Some(Err(_))) {
            to += if to < i && to > 0 { -1 } else { 1 };
        }
        if let Some(Ok(t)) = v.get(to as usize) {
            self.at = *t;
            self.top = self.top.min(to).max(to + 1 - self.rows);
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top += n.signum() * 2,
            Mouse::Down(1) | Mouse::Double => {
                let go = TOPICS[self.at].go;
                if let Some(i) = (0..go.len()).find(|i| Help::go(*i as i32, go.len() as i32, r).contains(x, y)) {
                    self.asks.push(Ask::Start(go[i].1.into()));
                } else if x < HELP_W && y >= 76 {
                    if let Some(Ok(i)) = self.list().get((self.top + (y - 76) / 26) as usize) {
                        self.at = *i;
                    }
                } else if x < HELP_W {
                    self.field.click(x - 12, HELP_W - 10);
                }
            }
            _ => return false,
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, p: &Path) -> bool {
        if let Some(i) = p.to_str().and_then(|p| p.parse().ok()).filter(|i| *i < TOPICS.len()) {
            self.at = i;
            self.field = Field::default();
            self.top = (contents().iter().position(|t| *t == Ok(i)).unwrap_or(0) as i32 - 4).max(0);
        }
        true
    }
    fn dump(&self) -> String {
        let t = &TOPICS[self.at];
        format!("{}\n{}\n{:?}", t.title, t.text, t.go)
    }
}

// --- Settings ----------------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub help: String,
}

/// The pages of Settings on this computer (settings --list).
pub fn pages() -> Vec<Page> {
    let out = Command::new(format!("{}/apps/settings", LIB)).arg("--list").env("KB_MEGABYTE", "1").stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.map_or(vec![], |o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 3).then(|| Page { id: f[0].into(), title: f[1].into(), help: f[2].into() })
            })
            .collect()
    })
}

/// What Looks has, as pages of Settings.
pub const LOOKS_PAGES: [(&str, &str, &str); 4] = [
    ("Looks", "Colours", "The look and the accent colour"),
    ("Wallpaper", "Wallpaper", "The picture on your desktop"),
    ("Screen", "Desktop and text size", "Larger text, dock and pointer"),
    ("Saver", "Screen saver", "What moves while you are away"),
];
/// Parts of Settings: the name, the pages in it, its picture.
const GROUPS: [(&str, &str, &str); 5] = [
    ("Looks and sound", " Looks Glass Wallpaper Screen Monitors Extend Saver Pet Desk Dock Night Light Off Sound Sounds Notes Access ", "mb:looks"),
    ("Connections", " Wi-Fi Bluetooth Network Printers Email Hotspot Remote ", "Settings:Wi-Fi"),
    ("Mouse, keys and time", " Mouse Haptics Keyboard Keys Date Clock Tiles Plugged ", "Settings:Mouse"),
    ("People", " Face Users Password Login Parental Domain Session ", "Users"),
    ("This computer", "", "OpenX"),
];

pub struct Prefs {
    field: Field,
    all: Vec<Page>,
    news: Option<Receiver<Vec<Page>>>,
    /// The part shown: 0 all of them, then the groups.
    part: usize,
    /// Each page: which one, and where it is drawn.
    spots: Vec<(usize, Rect)>,
    over: Option<usize>,
    top: i32,
    high: i32,
    asks: Vec<Ask>,
}
const PARTS_W: i32 = 184;

impl Prefs {
    pub fn new() -> Prefs {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut v = pages();
            // the pages of Looks come first, each by itself
            v.retain(|p| !LOOKS_PAGES.iter().any(|o| o.0 == p.id));
            let own = LOOKS_PAGES.iter().map(|(i, t, h)| Page { id: i.to_string(), title: t.to_string(), help: h.to_string() });
            v.splice(0..0, own);
            v.push(Page { id: "Pet".into(), title: "Desktop pet".into(), help: "A cat, a dog, a penguin and others".into() });
            v.insert(0, Page { id: "Face".into(), title: "Your picture".into(), help: "Choose, draw, or use a photo".into() });
            v.extend(TABS.iter().filter(|t| (t.id != "Light" || light().is_some()) && (t.id != "Haptics" || crate::haptic::present())).map(|t| Page { id: t.id.into(), title: t.title.into(), help: t.help.into() }));
            let _ = tx.send(v);
        });
        Prefs { field: Field::default(), all: vec![], news: Some(rx), part: 0, spots: vec![], over: None, top: 0, high: 0, asks: vec![] }
    }
    fn group(id: &str) -> usize {
        GROUPS.iter().position(|g| g.1.contains(&format!(" {} ", id))).unwrap_or(GROUPS.len() - 1)
    }
    fn found(&self) -> Vec<usize> {
        let q = self.field.get().to_lowercase().replace('-', "");
        (0..self.all.len())
            .filter(|i| {
                let p = &self.all[*i];
                let t = format!("{} {} {}", p.id, p.title, p.help).to_lowercase().replace('-', "");
                (!q.is_empty() || self.part == 0 || Prefs::group(&p.id) == self.part - 1) && q.split_whitespace().all(|w| t.contains(w))
            })
            .collect()
    }
    fn go(&mut self, i: usize) {
        self.asks.push(Ask::Start(format!("Settings:{}", self.all[i].id)));
    }
    fn part_box(i: usize) -> Rect {
        Rect::new(10, 62 + i as i32 * 40, PARTS_W - 20, 34)
    }
}

impl Native for Prefs {
    fn title(&self) -> String {
        "Settings".into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 520)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        // the parts at the left
        let side = Rect::new(r.x, r.y, PARTS_W, r.h);
        c.fill(side, mix(l.panel, l.line, 70));
        c.fill(Rect::new(side.right(), r.y, 1, r.h), mix(l.panel, l.text, 50));
        c.text_big(r.x + 18, r.y + 16, "Settings", l.text, 2);
        for (i, (name, icon)) in [("Everything", "Settings")].into_iter().chain(GROUPS.iter().map(|g| (g.0, g.2))).enumerate() {
            let q = Prefs::part_box(i).shift(r.x, r.y);
            let on = i == self.part && self.field.text.is_empty();
            if on {
                c.chip(q, l.accent);
            }
            icons::draw(c, q.x + 9, q.y + 9, 1, icon, "", "");
            c.text_fit(q.x + 34, q.y + 9, q.w - 40, name, if on { l.on_accent } else { l.text });
        }
        let b = Rect::new(side.right() + 1, r.y, r.w - PARTS_W - 1, r.h);
        self.field.draw(c, Rect::new(b.x + 16, r.y + 14, b.w - 32, 32), l, true);
        if self.field.text.is_empty() {
            c.text(b.x + 32, r.y + 22, "What would you like to change?", l.dim);
        }
        self.spots.clear();
        let v = self.found();
        let b = Rect::new(b.x, r.y + 56, b.w, r.h - 56);
        let old = c.push_clip(b);
        let cols = ((b.w - 24) / 250).max(1);
        let w = (b.w - 34 - (cols - 1) * 8) / cols;
        let mut y = b.y + 2 - self.top;
        for (g, (name, ..)) in GROUPS.iter().enumerate() {
            let mine: Vec<usize> = v.iter().copied().filter(|i| Prefs::group(&self.all[*i].id) == g).collect();
            if mine.is_empty() {
                continue;
            }
            c.text(b.x + 18, y + 4, name, l.accent);
            y += 28;
            for (k, i) in mine.iter().enumerate() {
                let q = Rect::new(b.x + 16 + k as i32 % cols * (w + 8), y + k as i32 / cols * 60, w, 54);
                let p = &self.all[*i];
                let on = self.over == Some(*i);
                c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                c.chip_in(q, 1, if on { mix(l.panel, l.accent, 60) } else { mix(l.panel, l.text, 14) });
                icons::draw(c, q.x + 11, q.y + 11, 2, &format!("Settings:{}", p.id), &fit(&p.title, 20), "system");
                c.text_fit(q.x + 55, q.y + 10, q.w - 62, p.title.split(": ").next().unwrap_or(""), l.text);
                c.text_fit(q.x + 55, q.y + 28, q.w - 62, &p.help, l.dim);
                self.spots.push((*i, q.shift(-r.x, -r.y)));
            }
            y += (mine.len() as i32 + cols - 1) / cols * 60 + 8;
        }
        self.high = y + self.top - b.y;
        if v.is_empty() {
            c.text_center(Rect::new(b.x, b.y + 30, b.w, 18), if self.news.is_some() { "One moment…" } else { "There is no setting for that. Try Help (F1)." }, l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 9, b.y, 7, b.h - 6), self.top, b.h, self.high, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter => {
                if let Some(i) = self.over.filter(|i| self.found().contains(i)).or(self.found().first().copied()) {
                    self.go(i);
                }
            }
            Sym::Down | Sym::Up | Sym::Tab => {
                let v: Vec<usize> = self.spots.iter().map(|s| s.0).collect();
                let at = v.iter().position(|i| Some(*i) == self.over);
                let to = match (at, k.sym) { (None, _) => 0, (Some(i), Sym::Up) => i.saturating_sub(1), (Some(i), _) => (i + 1).min(v.len().saturating_sub(1)) };
                self.over = v.get(to).copied();
                if let Some((_, q)) = self.spots.get(to) {
                    self.top = (self.top + (q.y - 90).min(0) + (q.bottom() - 500).max(0)).max(0);
                }
            }
            Sym::Esc if !self.field.text.is_empty() => self.field = Field::default(),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => {
                (self.top, self.over) = (0, None);
                return self.field.key(k);
            }
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let at = if y < 56 { None } else { self.spots.iter().find(|s| s.1.contains(x, y)).map(|s| s.0) };
        match m {
            Mouse::Move => return std::mem::replace(&mut self.over, at) != at,
            Mouse::Wheel(n) => self.top = (self.top + n * 14).clamp(0, (self.high - r.h + 60).max(0)),
            Mouse::Down(1) if x < PARTS_W => {
                if let Some(i) = (0..=GROUPS.len()).find(|i| Prefs::part_box(*i).contains(x, y)) {
                    (self.part, self.top, self.over, self.field) = (i, 0, None, Field::default());
                }
            }
            Mouse::Down(1) if y < 50 => self.field.click(x - PARTS_W - 17, r.w - PARTS_W - 33),
            Mouse::Down(1) => {
                if let Some(i) = at {
                    self.go(i);
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if let Some(v) = self.news.as_ref().and_then(|n| n.try_recv().ok()) {
            (self.all, self.news) = (v, None);
            return true;
        }
        false
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.found().iter().map(|i| format!("{} | {} | {}", self.all[*i].id, self.all[*i].title, self.all[*i].help)).collect::<Vec<_>>().join("\n")
    }
}

// --- the first look around ------------------------------------------------------------------------
pub struct Welcome {
    page: usize,
    s: HashMap<&'static str, String>,
    thumbs: Vec<Canvas>,
    name: String,
    asks: Vec<Ask>,
}
const SIZES: [(&str, &str); 4] = [("0", "Automatic"), ("1", "Small"), ("2", "Large"), ("3", "Largest")];
type Choice = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const WISHES: [Choice; 4] = [
    ("scale", "Text and pictures", &SIZES),
    ("pointer", "Mouse pointer", &[("1", "Normal"), ("2", "Large"), ("3", "Larger"), ("4", "Huge")]),
    ("dock", "The dock is", &[("left", "Left"), ("bottom", "Bottom"), ("right", "Right"), ("top", "Top")]),
    ("cat", "A pet on the desktop", &[("0", "No, thank you"), ("1", "Yes, please!")]),
];
const HINTS: [(&str, &str, &str); 4] = [
    ("mb:about", "Everything starts at the M", "Click the M in the dock, or press the logo key. Then choose, or type what you want."),
    ("OpenX", "Windows", "Drag them by the title. The three buttons: put away, as large as the screen, close."),
    ("Find", "The right mouse button", "Right-click on files, the desktop and programs to see what you can do with them."),
    ("Help", "Stuck? Press F1", "Help answers \"How do I…?\" and opens the right program for it."),
];
const FIRST: [(&str, &str); 6] = [("Settings:Wi-Fi", "Connect to Wi-Fi"), ("mb:browser", "Browse the web"), ("mb:shop", "Get more programs"), ("mb:edit", "Write something"), ("mb:solitaire", "Play a game"), ("mb:help", "Read the help")];

impl Welcome {
    pub fn new(s: &Settings) -> Welcome {
        let names = [("look", "dusk"), ("accent", ""), ("scale", "0"), ("pointer", "1"), ("dock", "left"), ("cat", "0"), ("pet_kind", "cat"), ("face", "")];
        let name = first_name();
        Welcome { page: 0, s: names.into_iter().map(|(k, d)| (k, s.get(k, d))).collect(), thumbs: vec![], name, asks: vec![] }
    }
    fn set(&mut self, k: &'static str, v: &str) {
        self.s.insert(k, v.into());
        self.asks.push(Ask::Set(k, v.into()));
    }
    fn thumb(i: i32) -> Rect {
        Rect::new(26 + i % 4 * 144, 84 + i / 4 * 98, 138, 92)
    }
    fn wish(row: i32, i: i32) -> Rect {
        Rect::new(204 + i * 98 + if row == 3 { i * 52 } else { 0 }, 98 + row * 56, if row == 3 { 146 } else { 94 }, 32)
    }
    fn first(i: i32) -> Rect {
        Rect::new(26 + i % 2 * 292, 96 + i / 2 * 76, 278, 64)
    }
    fn pet(i: i32) -> Rect {
        Rect::new(26 + i * 71, 324, 56, 38)
    }
    fn me(i: i32) -> Rect {
        Rect::new(26 + i % 9 * 63, 90 + i / 9 * 66, 58, 58)
    }
    const MORE: Rect = Rect::new(26, 296, 260, 32);
    const BACK: Rect = Rect::new(26, 388, 100, 32);
    const NEXT: Rect = Rect::new(470, 388, 126, 32);
}

impl Native for Welcome {
    fn title(&self) -> String {
        "Welcome".into()
    }
    fn size(&self) -> (i32, i32) {
        (622, 436)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let head = |c: &mut Canvas, t: &str, more: &str| {
            c.text_big(r.x + 26, r.y + 20, t, l.text, 2);
            c.text(r.x + 27, r.y + 58, more, l.dim);
        };
        match self.page {
            0 => {
                let q = Rect::new(r.x, r.y, r.w, 190);
                let w = wallpaper("hills", l, r.w.clamp(1, 900), 190);
                let old = c.push_clip(q);
                c.blit(&w.px, w.w, w.h, q.x, q.y);
                c.set_clip(old);
                icons::logo(c, r.x + 26 + 3, r.y + 39 + 3, 15, [l.line, l.line]);
                icons::logo(c, r.x + 26, r.y + 39, 15, [l.accent, l.glow]);
                let hello = if self.name.is_empty() { "Hello!".to_string() } else { format!("Hello, {}!", self.name) };
                let hello = fit(&hello, 200);
                c.text_big(r.x + 157, r.y + 63, &hello, l.line, 2);
                c.text_big(r.x + 155, r.y + 61, &hello, 0xffffff, 2);
                for (d, ink) in [(2, l.line), (0, 0xffffff)] {
                    c.text_big(r.x + 155 + d, r.y + 101 + d, "Welcome to Megabyte", if d > 0 { mix(l.line, 0, luma(l.line).min(200)) } else { ink }, 2);
                }
                let t = "This is your computer now. In the next minute you choose how it should look, and see how to get around.\n\nNothing here can break anything, and all of it can be changed again at any time.";
                for (i, s) in wrap(t, r.w - 60).iter().enumerate() {
                    c.text(r.x + 28, r.y + 214 + 20 * i as i32, s, l.text);
                }
            }
            1 => {
                head(c, "How should it look?", "Click one: it changes at once.");
                if self.thumbs.is_empty() {
                    self.thumbs = LOOKS.iter().map(|k| wallpaper("hills", &crate::look::shown(k, ""), 132, 66)).collect();
                }
                for (i, k) in LOOKS.iter().enumerate() {
                    let q = Welcome::thumb(i as i32).shift(r.x, r.y);
                    let on = k.id == self.s["look"];
                    let ring = if on { l.accent } else { l.line };
                    c.chip(q, ring);
                    let cut = c.corners(q, corner(q));
                    let q = q.inset(3);
                    c.fill(q, k.panel);
                    c.blit(&self.thumbs[i].px, 132, 66, q.x, q.y);
                    c.fill(Rect::new(q.x, q.y, 10, 66), k.panel);
                    c.fill(Rect::new(q.x + 2, q.y + 3, 6, 6), k.accent);
                    let w = Rect::new(q.x + 32, q.y + 12, 78, 44);
                    c.fill(w.shift(3, 3), k.line);
                    c.fill(w, k.line);
                    c.fill(w.inset(1), k.panel);
                    c.fill(Rect::new(w.x + 1, w.y + 1, w.w - 2, 9), k.accent);
                    for (n, wide) in [46, 60, 32].into_iter().enumerate() {
                        c.fill(Rect::new(w.x + 8, w.y + 16 + n as i32 * 8, wide, 2), if n == 0 { k.text } else { k.dim });
                    }
                    c.text_center(Rect::new(q.x, q.bottom() - 21, q.w, 18), k.name, k.text);
                    c.cut(&cut, ring);
                }
            }
            2 => {
                head(c, "Is it comfortable?", "Make things as large as you like them.");
                for (row, (k, label, v)) in WISHES.iter().enumerate() {
                    c.text(r.x + 28, r.y + 106 + 56 * row as i32, label, l.text);
                    for (i, (id, name)) in v.iter().enumerate() {
                        button(c, Welcome::wish(row as i32, i as i32).shift(r.x, r.y), name, l, *id == self.s[k]);
                    }
                }
                for (i, k) in crate::pets::KINDS.iter().enumerate() {
                    let on = self.s["cat"] == "1" && self.s["pet_kind"] == k.id;
                    let q = Welcome::pet(i as i32).shift(r.x, r.y);
                    c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                    c.chip_in(q, 1, if on { mix(l.panel, l.accent, 60) } else { mix(l.panel, l.text, 14) });
                    crate::pets::picture(c, q.x + 12, q.y + 6, 2, k, 0, 0, true);
                }
            }
            3 => {
                head(c, "This is you", "Choose a picture. It is on the lock screen and in Programs.");
                for i in 0..crate::face::count() {
                    let q = Welcome::me(i as i32).shift(r.x, r.y);
                    let on = self.s["face"] == i.to_string();
                    c.round(q, 28, if on { l.accent } else { mix(l.panel, l.text, 70) });
                    crate::face::round_picture(c, q.inset(if on { 3 } else { 1 }), Some(&crate::face::preset(i, crate::look::ACCENTS[(i * 5 + 3) % 12])), "", l);
                }
                button(c, Welcome::MORE.shift(r.x, r.y), "Draw one, or use a photo…", l, false);
            }
            4 => {
                head(c, "Good to know", "Four things, and you can find the rest yourself.");
                for (i, (icon, t, more)) in HINTS.iter().enumerate() {
                    let q = Rect::new(r.x + 26, r.y + 88 + 72 * i as i32, r.w - 52, 64);
                    well(c, q, l);
                    if i == 0 { icons::logo(c, q.x + 14, q.y + 14, 5, crate::look::sign(l)) } else { icons::draw(c, q.x + 16, q.y + 16, 2, icon, "", "") }
                    c.text(q.x + 66, q.y + 8, t, l.accent);
                    for (n, s) in wrap(more, q.w - 78).iter().take(2).enumerate() {
                        c.text(q.x + 66, q.y + 26 + 17 * n as i32, s, l.text);
                    }
                }
            }
            _ => {
                head(c, "What first?", "This page is in Programs, too: Welcome.");
                for (i, (id, t)) in FIRST.iter().enumerate() {
                    let q = Welcome::first(i as i32).shift(r.x, r.y);
                    button(c, q, "", l, false);
                    icons::draw(c, q.x + 16, q.y + 15, 2, id, "", "");
                    c.text(q.x + 64, q.y + 22, t, l.text);
                }
            }
        }
        for i in 0..6 {
            c.chip(Rect::new(r.x + r.w / 2 - 54 + i * 18, r.y + 399, 10, 10), if i as usize == self.page { l.accent } else { l.idle });
        }
        if self.page > 0 {
            button(c, Welcome::BACK.shift(r.x, r.y), "Back", l, false);
        }
        button(c, Welcome::NEXT.shift(r.x, r.y), ["Let's go", "Next", "Next", "Next", "Next", "Done"][self.page], l, true);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter | Sym::Right | Sym::Char(' ') if self.page < 5 => self.page += 1,
            Sym::Left | Sym::Backspace if self.page > 0 => self.page -= 1,
            Sym::Enter | Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if Welcome::NEXT.contains(x, y) {
            if self.page < 5 { self.page += 1 } else { self.asks.push(Ask::Close) }
            return true;
        }
        if Welcome::BACK.contains(x, y) && self.page > 0 {
            self.page -= 1;
            return true;
        }
        match self.page {
            1 => {
                if let Some(i) = (0..LOOKS.len()).find(|i| Welcome::thumb(*i as i32).contains(x, y)) {
                    self.set("accent", "");
                    self.set("look", LOOKS[i].id);
                }
            }
            2 => {
                for (row, (k, _, v)) in WISHES.iter().enumerate() {
                    if let Some(i) = (0..v.len()).find(|i| Welcome::wish(row as i32, *i as i32).contains(x, y)) {
                        self.set(k, v[i].0);
                    }
                }
                if let Some(i) = (0..crate::pets::KINDS.len()).find(|i| Welcome::pet(*i as i32).contains(x, y)) {
                    self.set("pet_kind", crate::pets::KINDS[i].id);
                    self.set("cat", "1");
                }
            }
            3 => {
                if let Some(i) = (0..crate::face::count()).find(|i| Welcome::me(*i as i32).contains(x, y)) {
                    crate::face::use_preset(i, crate::look::ACCENTS[(i * 5 + 3) % 12]);
                    self.set("face", &i.to_string());
                } else if Welcome::MORE.contains(x, y) {
                    self.asks.push(Ask::Start("Settings:Face".into()));
                }
            }
            5 => {
                if let Some(i) = (0..FIRST.len()).find(|i| Welcome::first(*i as i32).contains(x, y)) {
                    self.asks.push(Ask::Start(FIRST[i].0.into()));
                }
            }
            _ => {}
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("page {} {:?}", self.page, self.s["look"])
    }
}

// --- programs to get ----------------------------------------------------------------------------------
#[derive(Clone, Debug)]
struct Ware {
    id: String,
    package: String,
    desktop: String,
    cat: String,
    name: String,
    help: String,
    mb: String,
    there: bool,
}
pub struct Shop {
    all: Vec<Ware>,
    cats: Vec<String>,
    cat: usize,
    top: i32,
    rows: i32,
    looked: Instant,
    asks: Vec<Ask>,
    /// What is looked for: typed letters.
    query: String,
}
const SHOP_ROW: i32 = 58;
const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else if cfg!(target_arch = "x86") {
    "i386"
} else if cfg!(target_arch = "arm") {
    // (hard floats: armhf, the Pi 2 and 3; soft ones: armel, the Pi 1 and Zero)
    if cfg!(target_abi = "eabihf") { "armhf" } else { "armel" }
} else {
    "amd64"
};

impl Shop {
    pub fn new() -> Shop {
        Shop::with(&std::fs::read_to_string("/usr/share/kilobyte/shop.tsv").unwrap_or_default())
    }
    fn with(list: &str) -> Shop {
        let all: Vec<Ware> = list
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('|').collect();
                // (some are not there for every computer)
                let no = f.get(7).unwrap_or(&"");
                let here = !no.split(' ').any(|n| n == ARCH || (n == "forky" && Path::new("/etc/kilobyte/apple").exists()));
                (matches!(f.len(), 7 | 8) && here).then(|| Ware { id: f[0].into(), package: f[1].split(' ').next().unwrap_or("").into(), desktop: f[2].into(), cat: f[3].into(), name: f[4].into(), help: f[5].into(), mb: f[6].into(), there: false })
            })
            .collect();
        let mut cats = vec!["All".to_string()];
        for w in &all {
            if !cats.contains(&w.cat) {
                cats.push(w.cat.clone());
            }
        }
        let mut s = Shop { all, cats, cat: 0, top: 0, rows: 1, looked: Instant::now(), asks: vec![], query: String::new() };
        s.look();
        s
    }
    /// Which are installed; true when that changed.
    fn look(&mut self) -> bool {
        let mut new = false;
        for w in &mut self.all {
            // its entry in the menu, as the package itself says
            let list = std::fs::read_to_string(format!("/var/lib/dpkg/info/{}.list", w.package)).or_else(|_| std::fs::read_to_string(format!("/var/lib/dpkg/info/{}:{}.list", w.package, ARCH))).unwrap_or_default();
            if let Some(d) = list.lines().filter_map(|l| l.strip_prefix("/usr/share/applications/")?.strip_suffix(".desktop")).find(|d| !d.contains('/')) {
                // (a package with several: the one of the list)
                if !list.lines().any(|l| l == format!("/usr/share/applications/{}.desktop", w.desktop)) {
                    w.desktop = d.to_string();
                }
            }
            let there = Path::new("/usr/share/applications").join(format!("{}.desktop", w.desktop)).exists();
            new |= std::mem::replace(&mut w.there, there) != there;
        }
        new
    }
    fn shown(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        if !q.is_empty() {
            // in all of them, those whose name has it first
            let mut v: Vec<(bool, usize)> = self.all.iter().enumerate().filter(|(_, w)| q.split_whitespace().all(|p| format!("{} {} {}", w.name, w.help, w.cat).to_lowercase().contains(p))).map(|(i, w)| (!w.name.to_lowercase().contains(&q), i)).collect();
            v.sort();
            return v.into_iter().map(|(_, i)| i).collect();
        }
        (0..self.all.len()).filter(|i| self.cat == 0 || self.all[*i].cat == self.cats[self.cat]).collect()
    }
    fn tab(&self, i: usize) -> Rect {
        Rect::new(12, 74 + i as i32 * 32, 134, 28)
    }
    fn row(&self, k: i32, r: Rect) -> Rect {
        Rect::new(158, 74 + k * SHOP_ROW, r.w - 178, SHOP_ROW - 6)
    }
    fn buttons(q: Rect) -> [Rect; 2] {
        [Rect::new(q.right() - 84, q.y + 11, 74, 28), Rect::new(q.right() - 166, q.y + 11, 76, 28)]
    }
    fn run(&mut self, what: &str, i: usize) {
        let w = &self.all[i];
        let title = format!("{} {}", if what == "--get" { "Getting" } else { "Removing" }, w.name);
        self.asks.push(Ask::Run("Store".into(), title, vec![format!("{}/apps/store", LIB), what.into(), w.id.clone()]));
    }
}

impl Native for Shop {
    fn title(&self) -> String {
        "Get Programs".into()
    }
    fn size(&self) -> (i32, i32) {
        (700, 500)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text_big(r.x + 14, r.y + 10, "Get Programs", l.text, 2);
        c.text_fit(r.x + 15, r.y + 48, r.w - 30, "All of them are free. You need the Internet and your password.", l.dim);
        let f = Rect::new(r.right() - 274, r.y + 12, 254, 30);
        well(c, f, l);
        icons::draw(c, f.x + 7, f.y + 7, 1, "Find", "", "");
        if self.query.is_empty() {
            c.text_fit(f.x + 30, f.y + 7, f.w - 36, &format!("Type to search {} programs", self.all.len()), l.dim);
        } else {
            let x = c.text_fit(f.x + 30, f.y + 7, f.w - 40, &self.query, l.text);
            c.fill(Rect::new(x + 1, f.y + 7, 1, 16), l.text);
        }
        for (i, t) in self.cats.iter().enumerate() {
            button(c, self.tab(i).shift(r.x, r.y), t, l, i == self.cat && self.query.is_empty());
        }
        let v = self.shown();
        self.rows = ((r.h - 80) / SHOP_ROW).max(1);
        self.top = self.top.clamp(0, (v.len() as i32 - self.rows).max(0));
        for (k, i) in v.iter().skip(self.top as usize).take(self.rows as usize).enumerate() {
            let q = self.row(k as i32, r).shift(r.x, r.y);
            let w = &self.all[*i];
            well(c, q, l);
            let kind = match w.cat.as_str() { "Office" => "main", "Pictures" => "media", "Music and film" => "internet", "Learning" => "accessories", "Games" => "games", _ => "native" };
            let sign: String = w.name.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
            let own = format!("Apt:{}", w.desktop);
            if crate::appicon::of(&own, 32).is_some() { icons::draw(c, q.x + 11, q.y + 10, 2, &own, "", "") } else { icons::draw(c, q.x + 11, q.y + 10, 2, "", &sign, kind) }
            let wide = q.w - 56 - if w.there { 170 } else { 90 };
            let x = c.text_fit(q.x + 54, q.y + 8, wide, &w.name, l.text);
            if !w.there {
                c.text_fit(x + 10, q.y + 8, (wide - (x - q.x - 54) - 10).max(0), &format!("{} MB", w.mb), mix(l.dim, l.well, 60));
            }
            c.text_fit(q.x + 54, q.y + 27, wide, &w.help, l.dim);
            let [a, b] = Shop::buttons(q);
            button(c, a, if w.there { "Open" } else { "Get" }, l, !w.there);
            if w.there {
                button(c, b, "Remove", l, false);
            }
        }
        if self.all.is_empty() {
            c.text_center(r, "The list of programs is not here", l.dim);
        } else if v.is_empty() {
            c.text_center(r, "Nothing with these letters", l.dim);
        }
        scroll_mark(c, Rect::new(r.right() - 14, r.y + 74, 7, self.rows * SHOP_ROW - 6), self.top, self.rows, v.len() as i32, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let n = self.cats.len();
        match k.sym {
            Sym::Up => self.top -= 1,
            Sym::Down => self.top += 1,
            Sym::PageUp => self.top -= self.rows,
            Sym::PageDown => self.top += self.rows,
            Sym::Tab => {
                (self.cat, self.top) = ((self.cat + 1) % n, 0);
                self.query.clear();
            }
            Sym::Char(ch) if k.mods & !crate::keys::SHIFT == 0 && self.query.chars().count() < 30 => {
                self.query.push(ch);
                self.top = 0;
            }
            Sym::Backspace => {
                self.query.pop();
                self.top = 0;
            }
            Sym::Esc if !self.query.is_empty() => self.query.clear(),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top += n.signum(),
            Mouse::Down(1) => {
                if let Some(i) = (0..self.cats.len()).find(|i| self.tab(*i).contains(x, y)) {
                    (self.cat, self.top) = (i, 0);
                    self.query.clear();
                }
                let v = self.shown();
                for k in 0..self.rows {
                    let Some(i) = v.get((self.top + k) as usize).copied() else { break };
                    let [a, b] = Shop::buttons(self.row(k, r));
                    let there = self.all[i].there;
                    if a.contains(x, y) {
                        if there {
                            let id = format!("Apt:{}", self.all[i].desktop);
                            self.asks.push(Ask::Start(id));
                        } else {
                            self.run("--get", i);
                        }
                    } else if there && b.contains(x, y) {
                        self.run("--remove", i);
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.looked.elapsed() < Duration::from_secs(2) {
            return false;
        }
        self.looked = Instant::now();
        let new = self.look();
        if new {
            self.asks.push(Ask::Programs);
        }
        new
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.shown().iter().map(|i| format!("{} {}", self.all[*i].name, if self.all[*i].there { "installed" } else { "" })).collect::<Vec<_>>().join("\n")
    }
}

// --- sticky notes ----------------------------------------------------------------------------------------
const PAPERS: [u32; 6] = [0xffe27a, 0xffb8c9, 0xa8e6a3, 0xa9d8ff, 0xd9c2ff, 0xffffff];

pub fn stickies_dir() -> PathBuf {
    home().join(".local/share/megabyte/notes")
}
/// The notes there are, oldest first.
pub fn stickies() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(stickies_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    v.sort();
    v
}

pub struct Sticky {
    path: PathBuf,
    paper: usize,
    area: Area,
    drag: bool,
    asks: Vec<Ask>,
    saved: Instant,
    gone: bool,
}

impl Sticky {
    /// The note in this file, or a new one. Its first line is the paper's number.
    pub fn new(path: Option<&Path>) -> Sticky {
        let path = path.map_or_else(|| {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            stickies_dir().join(format!("{:014}.txt", t))
        }, Path::to_path_buf);
        let t = std::fs::read_to_string(&path).ok();
        let (paper, text) = match t.as_deref().and_then(|t| t.split_once('\n')) {
            Some((n, t)) => (n.trim().parse::<usize>().unwrap_or(0) % PAPERS.len(), t.to_string()),
            None => (stickies().len() % 5, String::new()),
        };
        Sticky { path, paper, area: Area::new(&text), drag: false, asks: vec![], saved: Instant::now(), gone: false }
    }
    fn save(&mut self) {
        self.area.changed = false;
        if self.gone {
            return;
        }
        if self.area.text().trim().is_empty() {
            let _ = std::fs::remove_file(&self.path);
            return;
        }
        let _ = std::fs::create_dir_all(stickies_dir());
        let _ = std::fs::write(&self.path, format!("{}\n{}", self.paper, self.area.text()));
    }
    fn colour(i: i32, r: Rect) -> Rect {
        Rect::new(8 + i * 22, r.h - 22, 16, 16)
    }
    fn bin(r: Rect) -> Rect {
        Rect::new(r.w - 26, r.h - 24, 20, 20)
    }
}

impl Native for Sticky {
    fn title(&self) -> String {
        let first: String = self.area.lines.first().map_or(String::new(), |l| l.iter().collect());
        if first.trim().is_empty() { "Note".into() } else { fit(first.trim(), 130) }
    }
    fn size(&self) -> (i32, i32) {
        (240, 210)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let paper = PAPERS[self.paper];
        c.fill(r, paper);
        let ink = Look { well: paper, panel: paper, text: 0x2a2433, dim: mix(paper, 0x2a2433, 120), accent: mix(paper, 0x2a2433, 190), on_accent: paper, ..*l };
        self.area.draw(c, Rect::new(r.x + 4, r.y + 8, r.w - 6, r.h - 36), &ink, true);
        if self.area.lines.len() == 1 && self.area.lines[0].is_empty() {
            c.text(r.x + 20, r.y + 8, "Write something down…", ink.dim);
        }
        for (i, p) in PAPERS.iter().enumerate() {
            let q = Sticky::colour(i as i32, r).shift(r.x, r.y);
            c.round(q, 5, if i == self.paper { 0x2a2433 } else { mix(paper, 0x2a2433, 70) });
            c.round(q.inset(2), 4, *p);
        }
        let b = Sticky::bin(r).shift(r.x, r.y);
        icons::draw(c, b.x + 2, b.y + 2, 1, "Trash", "", "");
    }
    fn key(&mut self, k: &Key) -> bool {
        if k.sym == Sym::F(1) {
            return false;
        }
        self.area.key(k)
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double if y > r.h - 28 => {
                if let Some(i) = (0..PAPERS.len()).find(|i| Sticky::colour(*i as i32, r).contains(x, y)) {
                    self.paper = i;
                    self.save();
                } else if Sticky::bin(r).contains(x, y) {
                    self.gone = true;
                    if self.path.exists() {
                        self.asks.push(Ask::Discard(vec![self.path.clone()]));
                    }
                    self.asks.push(Ask::Close);
                }
            }
            Mouse::Down(1) => {
                self.area.click(x - 8, y - 8, false);
                self.drag = true;
            }
            Mouse::Double => self.area.word(),
            Mouse::Move if self.drag => self.area.click(x - 8, y - 8, true),
            Mouse::Up(_) => self.drag = false,
            Mouse::Wheel(n) => self.area.scroll(n),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.area.changed && self.saved.elapsed() > Duration::from_millis(700) {
            self.saved = Instant::now();
            self.save();
        }
        false
    }
    fn closing(&mut self) -> bool {
        self.save();
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        self.area.insert(t);
        true
    }
    fn copy(&self) -> Option<String> {
        self.area.copy()
    }
    fn dump(&self) -> String {
        self.area.text()
    }
    fn shows(&self) -> Option<PathBuf> {
        Some(self.path.clone())
    }
}

/// Files that were changed last, for Programs: the newest first.
pub fn recent() -> Vec<PathBuf> {
    fn walk(d: &Path, deep: u32, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(m) = e.metadata() else { continue };
            if name.starts_with('.') || name.ends_with(".part") || out.len() > 5000 {
                continue;
            }
            if m.is_dir() {
                if deep > 0 {
                    walk(&e.path(), deep - 1, out);
                }
            } else if let Ok(t) = m.modified() {
                out.push((t, e.path()));
            }
        }
    }
    let mut v = vec![];
    for d in ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"] {
        walk(&home().join(d), 2, &mut v);
    }
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().take(24).map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (what is too long for its tile, with how much too long: MB_WIDTHS=1)
    #[test]
    fn words_fit_their_tiles() {
        let w = crate::gfx::text_width;
        let mut long: Vec<String> = TASKS.iter().filter(|t| w(t.2) > 178).map(|t| format!("program {} {}", w(t.2) - 178, t.2)).collect();
        let pages = LOOKS_PAGES.iter().map(|p| (p.1, p.2)).chain(crate::tune::TABS.iter().map(|t| (t.title, t.help)));
        long.extend(pages.filter(|p| w(p.1) > 214).map(|p| format!("setting {} {}", w(p.1) - 214, p.1)));
        if let Ok(f) = std::env::var("MB_PAGES") {
            for l in std::fs::read_to_string(f).unwrap_or_default().lines() {
                let v: Vec<&str> = l.split('\t').collect();
                if v.len() == 3 && w(v[2]) > 214 {
                    long.push(format!("kilobyte {} {}", w(v[2]) - 214, v[2]));
                }
            }
        }
        assert!(long.is_empty(), "too long for their tiles:\n{}", long.join("\n"));
    }

    #[test]
    fn help_finds_what_people_type() {
        for (q, want) in [("wifi", "Connect to Wi-Fi"), ("how do I print", "Print something"), ("deleted", "Get back something I threw away"), ("bigger text size", "Make everything larger"), ("screenshot", "Take a picture of the screen"), ("shut down", "Turn the computer off")] {
            let v = topics(q);
            assert!(v.first().is_some_and(|i| TOPICS[*i].title == want), "{}: {:?}", q, v.iter().map(|i| TOPICS[*i].title).collect::<Vec<_>>());
        }
        assert_eq!(topics("").len(), TOPICS.len());
        // every topic is in one chapter, and only there
        assert_eq!(contents().len(), TOPICS.len() + CHAPTERS.len());
        assert!((0..TOPICS.len()).all(|i| contents().iter().filter(|t| **t == Ok(i)).count() == 1));
        assert!(HINTS_FOR.iter().all(|h| TOPICS.iter().any(|t| t.title == h.2)));
        assert_eq!(TOPICS[13].title, "Move windows and make them larger");
        assert!(topics("xyzzy").is_empty());
    }

    #[test]
    fn everything_help_starts_is_there() {
        let own: Vec<&str> = crate::natives::TABLE.lines().map(|l| l.split('|').next().unwrap()).collect();
        let others = ["Share", "Network", "Video", "Print", "USB", "Shutdown", "Lock", "Backup", "Terminal", "Battery"];
        let ok = |id: &str| own.contains(&id) || others.contains(&id) || id.starts_with("Settings:");
        for t in TOPICS {
            assert!(t.go.iter().all(|g| ok(g.1)), "{}", t.title);
            // it fits into the window
            assert!(wrap(t.text, 720 - HELP_W - 50).len() * 18 <= 470 - 98 - 60 - 36 * t.go.len().saturating_sub(1), "{}", t.title);
        }
        assert!(TASKS.iter().all(|t| ok(t.0)) && FIRST.iter().all(|t| ok(t.0)));
    }

    #[test]
    fn a_note_is_kept() {
        let f = std::env::temp_dir().join(format!("mb-note-{}.txt", std::process::id()));
        std::fs::write(&f, "2\nmilk\nbread").unwrap();
        let mut s = Sticky::new(Some(&f));
        assert_eq!((s.paper, s.dump().as_str(), s.title().as_str()), (2, "milk\nbread", "milk"));
        s.key(&Key::parse("a").unwrap());
        assert!(s.area.changed);
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn programs_to_get_are_listed() {
        let mut s = Shop::with(&format!("# list\nchess|gnome-chess|org.gnome.Chess|Games|Chess|Play|3\nbad|line\nx|x|x|Games|Elsewhere|Not here|3|{}\n", ARCH));
        assert_eq!(s.all.len(), 1);
        for (q, n) in [("che", 1), ("play games", 1), ("zebra", 0)] {
            s.query = q.into();
            assert_eq!(s.shown().len(), n, "{}", q);
        }
        s.query.clear();
        assert_eq!((s.all.len(), s.cats.len()), (1, 2));
    }
}
