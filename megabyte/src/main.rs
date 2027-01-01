//! Megabyte: the desktop of Kilobyte with real pixels.
//!   megabyte                      the desktop, on this text console (or, where there is
//!                                 none, on the X server of $DISPLAY)
//!   megabyte --x [full|WxH]       on the X server: the whole screen, or a window
//!   megabyte --restore-console    text again, after a crash
//!   megabyte --dialog ...         dialog(1)'s boxes as forms, for the program in a window
//!   megabyte --native ID [FILE]   one of its own programs in this window
//!   megabyte --start ID           start a program or open a page ("Settings:Wi-Fi")
//!   megabyte --set KEY VALUE      change a setting of the desktop (Looks)
//!   megabyte --splash             the picture while the computer starts (root)
//!   megabyte --login FILE         the login screen (root; kb-login starts it)
//!   megabyte --script FILE        without a screen: do what FILE says (tests)
mod appicon;
mod apps;
mod ask;
mod calm;
mod console;
mod desk;
mod drives;
mod drm;
mod easy;
mod edit;
mod face;
mod fine;
mod font;
mod forecast;
mod form;
mod games;
mod haptic;
mod hdd;
mod setup;
mod buzz;
mod gate;
mod gfx;
mod glass;
mod greet;
mod guest;
mod icons;
mod json;
mod inside;
mod keys;
mod living;
mod lock;
mod look;
mod maker;
mod more;
mod natives;
mod news;
mod office;
mod pets;
mod phone;
mod visit;
mod voice;
mod play;
mod png;
mod podcasts;
mod qr;
mod cast;
mod remote;
mod rewind;
mod scenes;
mod splash;
mod sport;
mod sys;
mod talk;
mod term;
mod three;
mod tones;
mod tune;
mod valley;
mod vector;
mod web;
mod window;
mod wire;
mod x11;
mod wm;
mod words;
mod xapp;
mod xseat;
mod xserver;

use console::{Console, Input, Inputs, Screen};
use desk::{Desk, Want};
use keys::Key;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sys::{PollFd, POLLIN};
use xseat::{How, Seat};

/// The desktop cannot run here; Kilobyte shows its text-mode one instead.
const NOT_HERE: i32 = 3;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // the words in the chosen language (the login screen: the computer's)
    words::set_german(look::Settings::load().get("language", tune::usual("language")) == "de");
    let rc = match args.first().map(String::as_str) {
        None => session(),
        Some("--x") => {
            let how = match args.get(1).map(String::as_str) {
                None => How::Usual,
                Some("full") => How::Full,
                Some(s) => match s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))) {
                    Some((w, h)) => How::Window(w, h),
                    None => {
                        eprintln!("usage: megabyte --x [full | WIDTHxHEIGHT]");
                        std::process::exit(2);
                    }
                },
            };
            on_x(how, false)
        }
        Some("--version") => {
            println!("Megabyte Desktop {}\nStart animation {}", env!("CARGO_PKG_VERSION"), splash::VERSION);
            0
        }
        Some("--restore-console") => match Console::open() {
            Ok(c) => {
                c.text();
                0
            }
            Err(_) => 1,
        },
        Some("--script") if args.len() == 2 => match std::fs::read_to_string(&args[1]) {
            Ok(t) => script(&t),
            Err(e) => {
                eprintln!("megabyte: {}: {}", args[1], e);
                2
            }
        },
        Some("--splash") => splash::run(),
        Some("--goodbye") => splash::goodbye(args.get(1).map_or("poweroff", String::as_str)),
        Some("--login") if args.len() == 2 => greet::run(&args[1]),
        Some("--login-picture") => greet::picture(&args[1..]),
        Some("--sound") if args.len() == 2 => tones::alone(&args[1]),
        Some("--dialog") => ask::dialog(&args[1..]),
        Some("--native") if args.len() > 1 => ask::native(&args[1], args.get(2).map(String::as_str)),
        Some("--set") if args.len() == 3 => ask::set(&args[1], &args[2]),
        Some("--start") if args.len() == 2 => ask::start(&args[1]),
        _ => {
            eprintln!("usage: megabyte [--x [full | WIDTHxHEIGHT] | --restore-console | --script FILE | --version]");
            2
        }
    };
    std::process::exit(rc);
}

fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
    dir.join(format!("megabyte-{}-{}", sys::uid(), std::process::id()))
}

fn speed(n: i32) -> f32 {
    [0.6, 1.0, 1.6, 2.4][n.clamp(0, 3) as usize]
}

fn session() -> i32 {
    splash::end();
    xserver::wait_for_the_last();
    // On an X server of its own, if there can be one; else on the screen itself.
    if xserver::wanted() {
        match xserver::start() {
            Ok(server) => {
                let rc = on_x(How::Full, true);
                server.end();
                if rc != NOT_HERE {
                    return rc;
                }
                xserver::without("It started, but the desktop could not use it.");
            }
            Err(e) => {
                eprintln!("megabyte: no X server: {} (going on without)", e);
                xserver::without(&e.to_string());
            }
        }
    } else if let Some(why) = xserver::why_not() {
        xserver::without(why);
    }
    let opened = Console::open().and_then(|c| Screen::open().map(|s| (c, s)));
    let (mut con, mut screen) = match opened {
        Ok(v) => v,
        // (in a terminal of another desktop)
        Err(_) if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) => return on_x(How::Usual, false),
        Err(e) => {
            eprintln!("megabyte: no screen for pixels here: {}", e);
            return NOT_HERE;
        }
    };
    let set = look::Settings::load();
    screen.set_scale(set.int("scale", 0));
    let (w, h) = screen.size();
    let mut inputs = Inputs::new(con.keymap(), w, h);
    inputs.speed = speed(set.int("speed", 1));
    inputs.look();
    if !inputs.any() {
        con.text();
        eprintln!("megabyte: no access to the keyboard and mouse (/dev/input): is this user in the group \"input\"?");
        return NOT_HERE;
    }
    let caught = sys::catch(&[sys::SIGUSR1, sys::SIGTERM, sys::SIGHUP, sys::SIGINT, sys::SIGQUIT, sys::SIG_LEAVE, sys::SIG_ENTER]);
    let Ok(signals) = caught else { return NOT_HERE };
    if let Err(e) = con.graphics() {
        con.text();
        eprintln!("megabyte: {}", e);
        return NOT_HERE;
    }
    // Whatever goes wrong, the console comes back as text.
    let run = std::panic::AssertUnwindSafe(|| run(&mut con, &mut screen, &mut inputs, signals.as_raw_fd()));
    let rc = std::panic::catch_unwind(run).unwrap_or(4);
    inputs.grab(false);
    con.text();
    print!("\x1b[0m\x1b[2J\x1b[H");
    rc
}

/// The desktop as a program of an X server.
fn on_x(how: How, own: bool) -> i32 {
    if look::no_x() {
        eprintln!("megabyte: this is the noX edition: start it on a text console (Ctrl+Alt+F2), not on an X server");
        return NOT_HERE;
    }
    let since = Instant::now();
    let mut seat = Seat::open(how);
    // (its socket is there a moment before it listens)
    while own && since.elapsed() < Duration::from_secs(10) && seat.as_ref().is_err_and(|e| matches!(e.kind(), std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound)) {
        std::thread::sleep(Duration::from_millis(100));
        seat = Seat::open(how);
    }
    let mut seat = match seat {
        Ok(s) => s,
        Err(e) => {
            eprintln!("megabyte: no X server: {}", e);
            return NOT_HERE;
        }
    };
    let rc = desk_on_x(&mut seat);
    if own {
        seat.send_home();
    }
    rc
}

fn desk_on_x(seat: &mut Seat) -> i32 {
    let set = look::Settings::load();
    seat.screen.set_scale(set.int("scale", 0));
    let Ok(signals) = sys::catch(&[sys::SIGTERM, sys::SIGHUP, sys::SIGINT]) else { return NOT_HERE };
    let (w, h) = seat.screen.size();
    let mut desk = Desk::new(w, h, socket_path());
    (desk.on_x, desk.no_pointer) = (seat.wm.on, true);
    desk.set_scale(seat.screen.scale);
    let mut looked = Instant::now();
    let (mut look, mut paste) = (None::<(desk::Shoot, Instant)>, false);
    desk.greet();
    desk.at_start();
    loop {
        desk.tick();
        for want in std::mem::take(&mut desk.wants) {
            match want {
                Want::Logout => return 0,
                // (in the graphics card, so that the programs' windows have it, too)
                Want::Warm(n) => {
                    if !seat.wm.on || !seat.warm(n) {
                        seat.screen.warm = n;
                    }
                }
                Want::Speed(n) => seat.speed([-0.5, 0.0, 0.4, 0.8][n.clamp(0, 3) as usize]),
                // (on an X server the lowest light only: X would wake it at the next key)
                Want::Dark(_) | Want::Screens => {}
                Want::Repeat(delay, rate) => seat.repeat(delay, rate),
                Want::Rescale(n) => {
                    seat.screen.set_scale(n);
                    let (w, h) = seat.screen.size();
                    desk.set_scale(seat.screen.scale);
                    desk.resize(w, h);
                }
                // (these belong to the X server or need a console)
                Want::Console(..) => {
                    desk.console_done(0);
                    desk.note("Not here", "This needs the computer's own console: start Megabyte without X for it.", 12);
                }
                Want::SwitchConsole(_) => {}
                Want::Look(what) => look = Some((what, Instant::now())),
                Want::Paste => paste = true,
            }
        }
        if let Some((w, h)) = seat.resized.take() {
            let warm = seat.screen.warm;
            seat.screen = Screen::memory(w, h, seat.x.bpp as usize);
            seat.screen.warm = warm;
            seat.screen.set_scale(look::Settings::load().int("scale", 0));
            let (w, h) = seat.screen.size();
            desk.set_scale(seat.screen.scale);
            desk.resize(w, h);
        }
        if let Some(w) = desk.fine_wall.take() {
            seat.screen.wall = w;
        }
        desk.render(|c, r| seat.screen.show(c, r));
        seat.offer(desk.copied());
        seat.offer_picture(desk.copied_picture());
        let shown = seat.flush().and_then(|_| seat.point(desk.x_pointer())).and_then(|_| if seat.wm.on { seat.follow(&desk.x_plan()) } else { seat.x.flush() });
        if seat.wm.on && looked.elapsed() > Duration::from_secs(2) {
            // (typing in a program's window does not come here)
            looked = Instant::now();
            if seat.idle().is_some_and(|ms| ms < 2500) {
                desk.x_awake();
            }
        }
        // (after all of that is on the screen; what a menu covered needs a moment)
        if let Some((what, _)) = look.filter(|l| l.1.elapsed() > Duration::from_millis(if l.0 == desk::Shoot::Part { 220 } else { 60 })) {
            look = None;
            let p = seat.picture(desk.picture());
            desk.looked(what, p);
        }
        if std::mem::take(&mut paste) {
            std::thread::sleep(Duration::from_millis(40));
            seat.x.key(&keys::Key { sym: keys::Sym::Char('v'), mods: keys::CTRL, repeat: false });
            let _ = seat.x.flush();
        }
        if let Err(e) = shown {
            eprintln!("megabyte: the X server is gone: {}", e);
            return 0;
        }
        let mut fds: Vec<PollFd> = [signals.as_raw_fd(), seat.x.fd()].into_iter().chain(desk.fds()).map(|fd| PollFd { fd, events: POLLIN, revents: 0 }).collect();
        sys::wait_for(&mut fds, desk.patience());
        if fds[0].revents != 0 {
            return 0;
        }
        match seat.events() {
            Ok(v) => v.into_iter().for_each(|e| desk.input(e)),
            Err(_) => return 0,
        }
        std::mem::take(&mut seat.wm.news).into_iter().for_each(|f| f(&mut desk));
        if let Some(t) = seat.copied.take() {
            if seat.secret { desk.set_secret_clip(t) } else { desk.set_clip(t) }
        }
        if std::mem::take(&mut seat.closed) {
            desk.wish_logout();
        }
    }
}

/// The monitors again: another one, one less, or the setting changed.
fn reopen(screen: &mut Screen, desk: &mut Desk, inputs: &mut Inputs) {
    let warm = screen.warm;
    // (the old one goes first: a graphics card has one owner)
    *screen = Screen::memory(1, 1, 32);
    match Screen::open() {
        Ok(s) => *screen = s,
        Err(e) => {
            eprintln!("megabyte: the screen did not open again: {}", e);
            return;
        }
    }
    screen.warm = warm;
    screen.set_scale(look::Settings::load().int("scale", 0));
    let (w, h) = screen.size();
    inputs.resize(w, h);
    desk.set_scale(screen.scale);
    desk.resize(w, h);
    desk.set_screens(screen.screens());
    desk.hurt_all();
}

fn run(con: &mut Console, screen: &mut Screen, inputs: &mut Inputs, signals: i32) -> i32 {
    let mut look = None;
    let (w, h) = screen.size();
    let mut desk = Desk::new(w, h, socket_path());
    desk.set_scale(screen.scale);
    desk.set_screens(screen.screens());
    desk.greet();
    desk.at_start();
    let mut plugs = Instant::now();
    loop {
        desk.tick();
        for want in std::mem::take(&mut desk.wants) {
            match want {
                Want::Logout => return 0,
                Want::SwitchConsole(n) => con.switch(n),
                Want::Look(what) => look = Some(what),
                Want::Paste => {}
                Want::Speed(n) => inputs.speed = speed(n),
                Want::Warm(n) => screen.warm = n,
                Want::Dark(on) => screen.dark(on),
                Want::Repeat(delay, rate) => inputs.repeat(delay, rate),
                Want::Screens => reopen(screen, &mut desk, inputs),
                Want::Rescale(n) => {
                    screen.set_scale(n);
                    let (w, h) = screen.size();
                    inputs.resize(w, h);
                    desk.set_scale(screen.scale);
                    desk.resize(w, h);
                }
                Want::Console(argv, cwd) => {
                    inputs.grab(false);
                    screen.ours(false);
                    con.text();
                    print!("\x1b[0m\x1b[2J\x1b[H");
                    let _ = std::io::Write::flush(&mut std::io::stdout());
                    let env = [("KB_FULL_SCREEN".to_string(), "1".to_string())];
                    let rc = sys::on_console(&argv, Some(&cwd), &env, &["KILOBYTE_DESK", "KB_MEGABYTE", "KB_DESK_SOCK", "KB_WIN"]).unwrap_or(127);
                    let _ = con.graphics();
                    screen.ours(true);
                    inputs.map = con.keymap();
                    discard(inputs);
                    inputs.grab(true);
                    desk.console_done(rc);
                }
            }
        }
        if let Some(w) = desk.fine_wall.take() {
            screen.wall = w;
        }
        if con.active {
            desk.render(|c, r| screen.show(c, r));
            screen.flush();
        }
        if let Some(what) = look.take() {
            let p = screen.picture(desk.picture());
            desk.looked(what, p);
        }
        inputs.look();
        // a monitor plugged in or out (every three seconds)
        if con.active && plugs.elapsed() > Duration::from_secs(3) {
            plugs = Instant::now();
            if screen.plugs_changed() {
                reopen(screen, &mut desk, inputs);
            }
        }
        let mut fds: Vec<PollFd> = vec![PollFd { fd: signals, events: POLLIN, revents: 0 }];
        fds.extend(inputs.fds().into_iter().chain(desk.fds()).map(|fd| PollFd { fd, events: POLLIN, revents: 0 }));
        sys::wait_for(&mut fds, if con.active { desk.patience() } else { 250 });
        if fds[0].revents != 0 {
            let mut b = [0u8; 32];
            let n = sys::read_some(signals, &mut b).unwrap_or(0);
            for s in &b[..n] {
                match *s as i32 {
                    sys::SIG_LEAVE => {
                        inputs.grab(false);
                        screen.ours(false);
                        con.leave();
                    }
                    sys::SIG_ENTER => {
                        con.enter();
                        screen.ours(true);
                        discard(inputs);
                        inputs.grab(true);
                        desk.hurt_all();
                    }
                    sys::SIGINT | sys::SIGQUIT => {}
                    _ => return 0,
                }
            }
        }
        let ready: Vec<i32> = fds[1..].iter().filter(|f| f.revents != 0).map(|f| f.fd).collect();
        let events = inputs.read(&ready);
        // (what is typed on another console is not ours)
        if con.active {
            events.into_iter().for_each(|e| desk.input(e));
        }
    }
}

/// Forget what was typed for somebody else.
fn discard(inputs: &mut Inputs) {
    for _ in 0..200 {
        let fds = inputs.fds();
        if inputs.read(&fds).is_empty() {
            break;
        }
    }
    inputs.mods = 0;
}

/// Without a screen: one command a line.
fn script(text: &str) -> i32 {
    let mut desk = Desk::new(1280, 800, socket_path());
    let pass = |desk: &mut Desk, ms: u64| {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            desk.tick();
            if Instant::now() >= end {
                break;
            }
            let mut fds: Vec<PollFd> = desk.fds().into_iter().map(|fd| PollFd { fd, events: POLLIN, revents: 0 }).collect();
            sys::wait_for(&mut fds, 20);
        }
    };
    for (n, line) in text.lines().enumerate() {
        let (cmd, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let rest = rest.trim();
        let num: Vec<i32> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        let bad = |why: &str| {
            eprintln!("megabyte: line {}: {}: {}", n + 1, line, why);
            1
        };
        match (cmd, &num[..]) {
            ("" | "#", _) => {}
            ("size", [w, h]) => desk.resize(*w, *h),
            ("move", [x, y]) => desk.input(Input::Move(*x, *y)),
            ("click" | "double" | "right", [x, y]) => {
                let b = if cmd == "right" { 3 } else { 1 };
                desk.input(Input::Move(*x, *y));
                for _ in 0..if cmd == "double" { 2 } else { 1 } {
                    desk.input(Input::Button(b, true));
                    desk.input(Input::Button(b, false));
                }
            }
            ("press", _) => desk.input(Input::Button(1, true)),
            ("release", _) => desk.input(Input::Button(1, false)),
            ("wheel", [k]) => desk.input(Input::Wheel(*k)),
            ("key", _) => {
                for k in rest.split_whitespace() {
                    let Some(k) = Key::parse(k) else { return bad("no such key") };
                    desk.input(Input::Key(k));
                    if k.sym == keys::Sym::Super {
                        desk.input(Input::Released(k.sym));
                    }
                    pass(&mut desk, 30);
                }
            }
            ("type", _) => {
                for c in rest.chars() {
                    desk.input(Input::Key(Key::plain(keys::Sym::Char(c))));
                }
            }
            ("start", _) => desk.start(rest),
            ("greet", _) => desk.greet(),
            ("login", _) => desk.at_start(),
            ("sh", _) => {
                desk.open_term("Terminal", rest, "M", &["bash".into(), "-c".into(), rest.into()], None);
            }
            ("wait", [ms]) => pass(&mut desk, *ms as u64),
            ("until", _) => {
                let end = Instant::now() + Duration::from_secs(20);
                while !desk.dump().contains(rest) {
                    if Instant::now() > end {
                        return bad(&format!("not seen; the window shows:\n{}", desk.dump()));
                    }
                    pass(&mut desk, 50);
                    // (as on a screen: some lay things out when they are drawn)
                    desk.render(|_, _| {});
                }
            }
            // sounds as files: voice KIND call|happy|eat|play FILE, noise NAME FILE
            ("tone", _) => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let [set, id, file] = f[..] else { return bad("which set, which sound, which file?") };
                if let Err(e) = std::fs::write(file, voice::wav(&tones::sound(set, id, 100))) {
                    return bad(&e.to_string());
                }
            }
            ("voice" | "noise", _) => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let d = match f[..] {
                    [kind, what, _] => voice::voice(kind, match what { "happy" => voice::What::Happy, "eat" => voice::What::Eat, "play" => voice::What::Play, _ => voice::What::Call }),
                    [what, _] => voice::noise(what),
                    _ => return bad("what, and which file?"),
                };
                if let Err(e) = std::fs::write(f[f.len() - 1], voice::wav(&d)) {
                    return bad(&e.to_string());
                }
            }
            ("dump", _) => println!("{}", desk.dump()),
            // pictures by themselves: wall|pixels|saver|splash NAME WIDTH HEIGHT TENTHS FILE
            // valley MONTH DAY MINUTE WEATHER WIDTH HEIGHT FILE
            ("valley", _) => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
                let m = living::Moment::at(n(2), n(0) as usize - 1, n(1));
                let sky = living::named(f.get(3).unwrap_or(&"")).unwrap_or(more::Sky::Some);
                let since = Instant::now();
                let c = valley::paint(n(4), n(5), &m, &living::Air::of(sky, if f[3] == "snow" { -3.0 } else { 9.0 }, &m));
                println!("valley {} ms", since.elapsed().as_millis());
                if let Err(e) = png::save(Path::new(f[f.len() - 1]), &c.px, c.w, c.h) {
                    return bad(&e.to_string());
                }
            }
            ("picture", _) => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let [kind, name, w, h, t, file] = f[..] else { return bad("six words, please") };
                let (w, h, t) = (w.parse().unwrap_or(1280), h.parse().unwrap_or(800), t.parse::<f32>().unwrap_or(0.0) / 10.0);
                let l = look::chosen(&look::Settings::load());
                let began = Instant::now();
                let c = match kind {
                    "wall" => fine::paint(name, &l, w, h),
                    // (living/MONTH/SKY, and the time in minutes)
                    n if n.starts_with("living/") => {
                        let v: Vec<&str> = n.split('/').collect();
                        let m = living::Moment::at((t * 10.0) as i32, v[1].parse().unwrap_or(6), 15);
                        Some(living::paint(w, h, &m, &living::Air::of(living::named(v[2]).unwrap_or(more::Sky::Sun), 5.0, &m)))
                    }
                    "pixels" => Some(look::wallpaper(name, &l, w, h)),
                    "saver" => {
                        let mut s = three::Scene::new(w, h);
                        three::paint(&mut s, name, t, &l);
                        let mut c = gfx::Canvas::new(w, h);
                        s.onto(&mut c, gfx::Rect::new(0, 0, w, h));
                        Some(c)
                    }
                    _ => {
                        let mut c = gfx::Canvas::new(w, h);
                        splash::frame(&mut c, t);
                        Some(c)
                    }
                };
                println!("{} {} {}x{}: {} ms", kind, name, w, h, began.elapsed().as_millis());
                if let Some(Err(e)) = c.map(|c| png::save(Path::new(file), &c.px, c.w, c.h)) {
                    return bad(&e.to_string());
                }
            }
            ("shot", _) => {
                pass(&mut desk, 1);
                desk.hurt_all();
                let mut saved = Ok(());
                desk.render(|c, r| {
                    if r == c.all() {
                        saved = png::save(Path::new(rest), &c.px, c.w, c.h);
                    }
                });
                if let Err(e) = saved {
                    return bad(&e.to_string());
                }
            }
            _ => return bad("not understood"),
        }
        pass(&mut desk, 5);
        if desk.wants.contains(&Want::Logout) {
            println!("logged out");
            return 0;
        }
        for w in std::mem::take(&mut desk.wants) {
            println!("wants {:?}", w);
            if let Want::Look(what) = w {
                desk.render(|_, _| ());
                let p = desk.picture().clone();
                desk.looked(what, p);
            }
            if matches!(w, Want::Console(..)) {
                desk.console_done(125);
            }
        }
    }
    0
}
