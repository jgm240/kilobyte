// The Megabyte page: the start-up picture, the twelve looks and the pets.
// The colours, the animals and what they say are Megabyte's own
// (megabyte/src/look.rs, pets.rs and splash.rs on the megabyte branch).
(function () {
  "use strict";
  var LOOKS = [
    {"id": "dusk", "name": "Dusk", "panel": "2d2a47", "well": "201d35", "line": "0f0d1c", "edge": "4a4570", "text": "f6ecd9", "dim": "a79fc4", "accent": "ff7a59", "on_accent": "2a0f14", "idle": "423d66", "sky": ["1a1633", "3a2358", "7a3068", "d65a5e", "ffb067"], "hills": ["4b2a5e", "2c1f49", "171430"], "glow": "ffe3a3"},
    {"id": "paper", "name": "Paper", "panel": "f1e6cf", "well": "fffaf0", "line": "3a3042", "edge": "ffffff", "text": "2c2436", "dim": "857890", "accent": "2f8f83", "on_accent": "fffaf0", "idle": "d5c6ab", "sky": ["8cc9cf", "a9d8d0", "cfe6cf", "f3ecc8", "fbe0ae"], "hills": ["9dbb8a", "6f9b78", "477a69"], "glow": "fffbe8"},
    {"id": "mint", "name": "Mint", "panel": "1f3a3c", "well": "15292c", "line": "081517", "edge": "35605f", "text": "e6f7ea", "dim": "8fb8ae", "accent": "5fe0a0", "on_accent": "07261a", "idle": "2f5654", "sky": ["0b1e2b", "10394a", "17605f", "3a9a7b", "b4e39a"], "hills": ["1d5a55", "12403f", "0a2629"], "glow": "f2ffd0"},
    {"id": "frost", "name": "Frost", "panel": "dfe8f2", "well": "f8fbff", "line": "27324a", "edge": "ffffff", "text": "1d2740", "dim": "6d7b98", "accent": "4a63d8", "on_accent": "ffffff", "idle": "b9c8dc", "sky": ["5a7fc4", "82a6dc", "aecbec", "d6e6f6", "f6f4f0"], "hills": ["c4d6ea", "96b1d2", "6484b0"], "glow": "ffffff"},
    {"id": "amber", "name": "Amber", "panel": "221703", "well": "150e01", "line": "000000", "edge": "4e360a", "text": "ffc04a", "dim": "b07c1e", "accent": "ffb000", "on_accent": "1a1000", "idle": "3c2a08", "sky": ["080500", "150e01", "2c1d04", "5a3c08", "a06c10"], "hills": ["3a2706", "231703", "0e0900"], "glow": "ffd070"},
    {"id": "ocean", "name": "Ocean", "panel": "16324f", "well": "0e2339", "line": "06121f", "edge": "2d5a83", "text": "e8f4ff", "dim": "93b4d1", "accent": "3fd0e0", "on_accent": "04222b", "idle": "24496c", "sky": ["081a33", "0f3560", "1d6590", "4fb0c4", "d8f0d0"], "hills": ["1a5578", "10395a", "08203a"], "glow": "fff3c4"},
    {"id": "candy", "name": "Candy", "panel": "ffe3ee", "well": "fff7fa", "line": "4a2440", "edge": "ffffff", "text": "43203a", "dim": "9a6a88", "accent": "d83a86", "on_accent": "ffffff", "idle": "f2bfd4", "sky": ["b59af0", "d6a8ee", "f4b4dc", "ffcbd6", "ffeccf"], "hills": ["f59ec4", "d97cb4", "a85c9c"], "glow": "fffbe0"},
    {"id": "peach", "name": "Peach", "panel": "ffe9d6", "well": "fff9f2", "line": "4a2c22", "edge": "ffffff", "text": "45281f", "dim": "9a7362", "accent": "d9532f", "on_accent": "ffffff", "idle": "f0c8ac", "sky": ["7fb4d8", "b9cfd8", "f2d6bc", "ffc398", "ffe6b8"], "hills": ["e8a37c", "c77a62", "8f5450"], "glow": "fff8dc"},
    {"id": "lilac", "name": "Lilac", "panel": "e9e2f8", "well": "faf7ff", "line": "332a4a", "edge": "ffffff", "text": "2d2542", "dim": "7d7199", "accent": "7447d0", "on_accent": "ffffff", "idle": "cbbfe6", "sky": ["7f86d8", "a49be0", "c8b2e8", "e6ccec", "fbe6ea"], "hills": ["b39ad8", "8a74bc", "5f5092"], "glow": "ffffff"},
    {"id": "cocoa", "name": "Cocoa", "panel": "3c2a24", "well": "2a1c18", "line": "140c0a", "edge": "66493e", "text": "fbeedd", "dim": "c2a28e", "accent": "f0b060", "on_accent": "2c1804", "idle": "56403a", "sky": ["24161a", "4a2a2c", "7d443a", "c07a4c", "f5cf8a"], "hills": ["5c3a30", "3e2622", "211311"], "glow": "ffe9b8"},
    {"id": "slate", "name": "Slate", "panel": "2a2e36", "well": "1d2026", "line": "0b0d10", "edge": "4b5260", "text": "eef1f6", "dim": "9ea7b6", "accent": "6aa8ff", "on_accent": "061a33", "idle": "3d434e", "sky": ["12151c", "222a38", "3c4a60", "708098", "c8d2dc"], "hills": ["3a4456", "262e3c", "141a24"], "glow": "f4f7ff"},
    {"id": "contrast", "name": "Contrast", "panel": "000000", "well": "000000", "line": "6a6a6a", "edge": "ffffff", "text": "ffffff", "dim": "d0d0d0", "accent": "ffe600", "on_accent": "000000", "idle": "303030", "sky": ["000000", "0a0a0a", "141414", "222222", "3a3a3a"], "hills": ["262626", "161616", "080808"], "glow": "ffffff"}
  ];
  var PETS = [
    {"name": "Cat", "art": ["................", "#.........#...#.", "#o#......#o#.#o#", ".#o#.....#ooooo#", ".#o#....#oeoooeo", "..#o####ooooopoo", "..#ososososowww#", "..#ooooooooo###.", "..#owwwwwwoo#...", "..#oo####oo#....", "..#o#....#o#....", "..##.....##.....", ".#o#.#o##o#.....", ".##..##.##......", "...#o#...#o#....", "...##....##....."], "coat": ["#f0a04b", "#c9702f", "#fff3dc"], "pet": "Mochi", "quick": 1.0, "says": ["Purrrrr.", "A little to the left. Yes. There.", "Behind the ear, please.", "Do not stop.", "You may do that for exactly nine more seconds.", "Prrrr… you will do.", "That is enough. No, wait. Go on.", "My engine is running.", "I opened a window once. Now I sit in it.", "The mouse here does not taste of anything. I checked.", "Save now and then. Ctrl+S! I would, if I had thumbs.", "I am not sleeping. I am looking at the inside of my eyelids."]},
    {"name": "Dog", "art": ["................", "#........####...", "##......#ossso#.", ".#o#....#soeoo##", "..#o####ssooooo#", "..#ooooosoowww#.", "..#oooooooo###..", "..#owwwwwoo#....", "..#oooooooo#....", "..#oo####oo#....", "..#o#....#o#....", "..##.....##.....", ".#o#....#o#.....", ".##.....##......", "...#o#....#o#...", "...##.....##...."], "coat": ["#b8763c", "#7a4a24", "#f4e0c0"], "pet": "Bello", "quick": 1.35, "says": ["More! More! More!", "Oh yes. Belly too?", "My leg does that by itself!", "You are my favourite. Everybody is. But you more.", "Wag wag wag wag.", "I love this. I love you. I love that chair.", "Again?", "This is the best hand in the world.", "You are back! You were gone for a whole minute!", "Is it walk time? Is it now? Now?", "I guarded the desktop. Nobody took anything.", "Who is a good computer? You are!"]},
    {"name": "Penguin", "art": ["................", ".....#####......", "....#ooooo#.....", "....#owewe#.....", "....#owyyy#.....", "...#oowwwoo#....", "..#oowwwwwoo#...", "..#oowwwwwoo#...", "..#o#wwwww#o#...", "...##wwwww##....", "....#######.....", "....yyy.yyy.....", "....#######.....", "...yyy..yyy.....", "....#######.....", ".....yyy..yyy..."], "coat": ["#2a2e44", "#1a1c2c", "#ffffff"], "pet": "Pip", "quick": 0.7, "says": ["Honk honk.", "Careful with the suit.", "Warm hands. Unusual. Nice.", "I shall lean on you a little.", "Flap flap flap!", "You may join the colony.", "My feet are doing the happy dance.", "Hm. Yes. Very good.", "I am always dressed for the occasion.", "I would run, but then I would fall. So I waddle.", "Your computer is nicely cool. Well done.", "Do you know who invented sliding? We did."]},
    {"name": "Rabbit", "art": [".........##.##..", "........#o##o#..", "........#p##p#..", "........#oooo##.", "........#ooeooo#", "..######ooooopp#", ".#oooooooowww##.", "wwooooooooww#...", "ww#osoooooo#....", "..#osssoooo#....", "..#ooo###oo#....", "...####..###....", "..#oo#..#oo#....", ".####....###....", "...#ooo#oo#.....", "....###.###....."], "coat": ["#f6f2ee", "#d8ccc4", "#ffffff"], "pet": "Hops", "quick": 1.5, "says": ["So soft, I know.", "Between the ears. Yes.", "I flop over now. That is a compliment.", "My heart goes very fast. It always does.", "Gentle. Thank you.", "Chatter, chatter. That is my purring.", "Again, from nose to tail.", "You have quiet hands.", "Hop, hop. That is how I scroll.", "I am all ears. Literally.", "Did you hear that? I did. I hear everything.", "I multiplied two numbers. They became forty."]},
    {"name": "Fox", "art": ["..........#...#.", ".........#o#.#o#", ".........#ooooo#", "###.....#oeoooeo", "#ww#####ooooowww", "#woooooosooowww#", ".#oooooooooo###.", "..##ooowwwoo#...", "....#oo###oo#...", "....#s#..#s#....", "....#s#..#s#....", "....##...##.....", "...#s#....#s#...", "...##.....##....", ".....#s##s#.....", ".....##.##......"], "coat": ["#e8702c", "#4a2c24", "#ffffff"], "pet": "Reineke", "quick": 1.25, "says": ["You found the good spot. Clever.", "Mind the tail. It is precious.", "I allow this. Tell nobody.", "Heh. That tickles.", "Hmm. We could be friends.", "Yip.", "My fur is winter quality, you know.", "I trust you a little more now.", "Psst. Right-click. That is where the clever things are.", "I know a shortcut. I know all of them: look in Help.", "The grapes were not sour. I simply had the wrong password.", "Trust, but look at the address first."]},
    {"name": "Duck", "art": ["................", ".........####...", "........#oooo#..", "........#ooeoyy.", "........#oooyyyy", ".##.....#ooo#...", "#oo######ooo#...", "#ooosssooooo#...", ".#oossssoooo#...", "..##ooooooo#....", "....#######.....", "......yy.yy.....", "....#######.....", ".....yy...yy....", "....#######.....", ".......yyyy....."], "coat": ["#f5cf42", "#d8a628", "#fff4c0"], "pet": "Quax", "quick": 0.9, "says": ["Quack quack quack!", "Against the feathers? With them, please.", "That deserves a wiggle.", "Fluffy, am I not?", "I shall float on that all day.", "Wiggle wiggle.", "You have good hands for a goose.", "Hm-quack.", "Quack.", "Tell me your problem, slowly, from the beginning. … There, you see? You found it yourself.", "Calm on top, paddling below. Like you.", "Water off my back. Try it with rude emails."]},
    {"name": "Hedgehog", "art": ["................", "................", "................", "....s.s.s.s.....", "..s#s#s#s#s#s...", ".s#sssssssss#...", ".#ssosssossss##.", "s#sssssssssoooo#", ".#sosssossoeooo.", ".#ssssssooooooo#", "..#ooooooooo##..", "...##.##.##.....", "..#ooooooooo##..", "..##..##..##....", "..#ooooooooo##..", "....##.##.##...."], "coat": ["#f0d8b0", "#7a5638", "#fff4e0"], "pet": "Iggy", "quick": 0.6, "says": ["With the spines, please, not against them.", "I unrolled for you. That is rare.", "Snuffle. That means thank you.", "Careful. Good. Very good.", "My belly is soft. That is a secret.", "Nobody ever does that.", "Hmmmm.", "You are braver than most.", "I am prickly outside and nice inside.", "Snuffle, snuffle. Something smells of new files.", "When it is all too much, roll up for a minute. Breathe helps.", "Slowly. There is no hurry on this desktop."]},
    {"name": "Turtle", "art": ["................", "................", "................", "....######......", "...#sosossos#...", "..#soosoosoo#...", ".#soosoosoos###.", ".#ssssssssss#ww#", "..##########wwew", ".#wwwwwwwwwwwww#", "..#ww#....#ww#..", "..####....####..", ".#ww#......#ww#.", ".####......####.", "...#ww#..#ww#...", "...####..####..."], "coat": ["#8fcf4a", "#3f8a3c", "#d0dc8c"], "pet": "Schildi", "quick": 0.35, "says": ["Oh. … That is nice.", "On the shell I feel it a minute later. … There it is.", "Thank you, young one.", "A little further back. No hurry.", "Mmmmmm.", "I shall remember this for eighty years.", "My shell shines now.", "You have patience. I like that.", "Hello. … I began to say that yesterday.", "I am one hundred and four. In my day we had one window.", "I carry my house with me. You have a USB stick.", "The hare is faster. The hare is also asleep."]}
  ];

  var still = window.matchMedia && matchMedia("(prefers-reduced-motion: reduce)").matches;
  var look = LOOKS[0];

  // --- the picture: night turns to morning, blocks become the sign ------------------------------
  var BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
  var SIGN = ["##...##", "###.###", "#######", "##.#.##", "##...##", "##...##"];
  function rgb(h) { var n = parseInt(h, 16); return [n >> 16, n >> 8 & 255, n & 255]; }
  function mix(a, b, f) { return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]; }
  function css(c) { return "rgb(" + (c[0] | 0) + "," + (c[1] | 0) + "," + (c[2] | 0) + ")"; }
  function unit(x) { return x < 0 ? 0 : x > 1 ? 1 : x; }
  function ease(x) { x = unit(x); return x * x * (3 - 2 * x); }
  function hash(x, y) {
    var h = Math.imul(x, 0x9e3779b1) ^ Math.imul(y, 0x85ebca77);
    h ^= h >>> 15; h = Math.imul(h, 0xc2b2ae3d);
    return (h ^ h >>> 13) >>> 0;
  }
  var NIGHT = [5, 4, 12];

  // Everything that only changes while the sun rises, kept until it does.
  function ground(s, dawn) {
    var g = s.back.getContext("2d"), w = s.w, h = s.h, e = ease(dawn);
    var sky = look.sky.map(rgb), img = g.createImageData(w, h), d = img.data;
    for (var y = 0; y < h; y++) {
      var row = [];
      for (var b = 0; b < 4; b++) {
        var v = Math.floor(y / h * 4 * (0.45 + 0.55 * e) * 5 + BAYER[y & 3][b] / 16) / 5, i = Math.min(3, v | 0);
        var p = mix(sky[i], sky[i + 1], unit(v - i));
        row.push(mix(mix(p, NIGHT, 0.586), p, 0.156 + 0.844 * e));
      }
      for (var x = 0; x < w; x++) {
        var c = row[x & 3], o = (y * w + x) * 4;
        d[o] = c[0]; d[o + 1] = c[1]; d[o + 2] = c[2]; d[o + 3] = 255;
      }
    }
    g.putImageData(img, 0, 0);
  }
  function hills(g, w, h, dawn, high) {
    for (var k = 0; k < 3; k++) {
      var body = rgb(look.hills[k]);
      body = mix(mix(body, NIGHT, 0.47), body, ease(dawn));
      var rim = css(mix(body, rgb(look.sky[4]), 0.43 * dawn));
      for (var x = 0; x < w; x++) {
        var u = x / h + k * 2.7;
        var wave = Math.sin(u * (3.1 + k)) * 0.05 + Math.sin(u * (7.3 - k)) * 0.025 + Math.sin(u * 17) * 0.008;
        var top = h * (high + 0.075 * k - wave) | 0;
        g.fillStyle = css(body); g.fillRect(x, top, 1, h - top);
        g.fillStyle = rim; g.fillRect(x, top, 1, 1);
      }
    }
  }
  function sun(g, x, y, r) {
    g.fillStyle = "#" + look.glow;
    for (var j = -r; j <= r; j++) {
      var cut = j > r / 6 && (j - (r / 6 | 0)) % Math.max(3, r / 5 | 0) < 1 + ((j - r / 6) / 8 | 0);
      var half = Math.sqrt(r * r - j * j) | 0;
      if (!cut) g.fillRect(x - half, y + j, 2 * half, 1);
    }
  }
  function draw(s, t) {
    var g = s.g, w = s.w, h = s.h, dawn = Math.round(unit(t / 6) * 48) / 48;
    if (s.dawn !== dawn || s.look !== look) { ground(s, dawn); s.dawn = dawn; s.look = look; }
    g.drawImage(s.back, 0, 0);
    g.fillStyle = "#" + look.glow;
    for (var i = 0; i < 90; i++) {
      var blink = (Math.sin(t * (0.8 + i % 5 * 0.35) + i) + 1) / 2;
      g.globalAlpha = blink * 0.82 * (1 - 0.75 * dawn);
      g.fillRect(hash(i, 1) % w, hash(i, 2) % (h * 0.6 | 0), 1, 1);
    }
    g.globalAlpha = 1;
    sun(g, w * s.sunx | 0, h * 1.02 - h * s.rise * ease(t / 5) | 0, h * 0.17 | 0);
    hills(g, w, h, dawn, s.high);
    if (!s.sign) return;
    var n = Math.max(4, h / 26 | 0), x0 = (w - n * 7) / 2 | 0, y0 = h * 0.2 - n * 3 | 0;
    var accent = rgb(look.accent), glow = rgb(look.glow), line = rgb(look.line), white = [255, 255, 255];
    var order = 0, last = 2.45;
    for (var row = 5; row >= 0; row--) {
      for (var col = 0; col < 7; col++) {
        if (SIGN[row][col] !== "#") continue;
        var start = 0.35 + order++ * 0.052 + hash(col, row) % 100 * 0.001, f = unit((t - start) / 0.5);
        if (f <= 0) continue;
        var hop = f === 1 ? unit(1 - (t - start - 0.5) / 0.16) : 0;
        var y = y0 + row * n;
        y = y - (1 - f * f) * (y + n) - hop * (1 - hop) * 4 * n * 0.22 | 0;
        var x = x0 + col * n, gleam = Math.abs(((t - last - 0.2) % 3.2) * 9 - (col + row * 0.7));
        var face = row > 2 ? glow : accent;
        if (t > last + 0.2 && gleam < 1.4) face = mix(face, white, (1.4 - gleam) * 0.47);
        g.fillStyle = css(mix(line, rgb(look.sky[1]), 0.23)); g.fillRect(x + n / 5 | 0, y + n / 5 | 0, n, n);
        g.fillStyle = css(mix(face, line, 0.43)); g.fillRect(x, y, n, n);
        g.fillStyle = css(face); g.fillRect(x, y, n - 1, n - 1);
        g.fillStyle = css(mix(face, white, 0.43)); g.fillRect(x, y, n - 1, 1);
        g.fillStyle = css(mix(face, white, 0.23)); g.fillRect(x, y, 1, n - 1);
      }
    }
  }

  function scene(canvas, opts) {
    var s = opts;
    s.g = canvas.getContext("2d"); s.back = document.createElement("canvas");
    s.fit = function () {
      s.w = canvas.width = s.back.width = Math.max(2, Math.ceil(canvas.clientWidth / 2));
      s.h = canvas.height = s.back.height = Math.max(2, Math.ceil(canvas.clientHeight / 2));
      s.dawn = -1;
    };
    s.fit();
    return s;
  }
  var END = 30, began = performance.now(), shown = true;
  var hero = scene(document.getElementById("start"), { sign: true, high: 0.8, rise: 0.2, sunx: 0.5 });
  var field = scene(document.getElementById("ground"), { high: 0.62, rise: 0.62, sunx: 0.8 });
  function time() { return still ? END : (performance.now() - began) / 1000 * 1.5; }
  function redraw() { draw(hero, time()); draw(field, END); }
  window.addEventListener("resize", function () { hero.fit(); field.fit(); redraw(); });
  if (window.IntersectionObserver) {
    new IntersectionObserver(function (e) { shown = e[e.length - 1].isIntersecting; }).observe(document.getElementById("start"));
  }

  // --- the looks --------------------------------------------------------------------------------
  var desk = document.getElementById("desk"), looks = document.querySelector(".looks");
  function wear(l, keep) {
    look = l;
    var set = { "--panel": l.panel, "--well": l.well, "--line": l.line, "--edge": l.edge, "--text": l.text, "--dim": l.dim,
      "--accent": l.accent, "--on-accent": l.on_accent, "--sky": l.sky[1] };
    for (var k in set) document.documentElement.style.setProperty(k, "#" + set[k]);
    desk.src = "mb/desk-" + l.id + ".webp";
    desk.alt = "Megabyte's desktop in the look " + l.name + ": a dock on the left, the windows Documents and Pixel Paint with a red heart, and a ginger cat walking along the lower edge";
    looks.querySelectorAll("button").forEach(function (b) { b.setAttribute("aria-pressed", b.value === l.id ? "true" : "false"); });
    if (keep) { try { localStorage.setItem("megabyte-look", l.id); } catch (e) { /* not kept */ } }
    redraw();
  }
  LOOKS.forEach(function (l) {
    var b = document.createElement("button");
    b.type = "button"; b.value = l.id; b.textContent = l.name;
    b.style.background = "#" + l.panel; b.style.color = "#" + l.text; b.style.setProperty("--dot", "#" + l.accent);
    b.addEventListener("click", function () { wear(l, true); });
    looks.appendChild(b);
  });
  var saved = null;
  try { saved = localStorage.getItem("megabyte-look"); } catch (e) { /* private window */ }
  var first = LOOKS.filter(function (l) { return l.id === saved; })[0] || LOOKS[0];
  if (first !== LOOKS[0]) began -= 10000;      // the night is for Dusk; the others begin by day
  wear(first);

  // --- the pets ---------------------------------------------------------------------------------
  function animal(canvas, k, step, right) {
    var g = canvas.getContext("2d"), rows = k.art.slice(0, 10).concat(k.art.slice(10 + step * 2, 12 + step * 2));
    var ink = { "#": "#2a1d2e", o: k.coat[0], s: k.coat[1], w: k.coat[2], e: "#16121c", p: "#e8798f", y: "#f5a030" };
    canvas.width = 16; canvas.height = 12;
    rows.forEach(function (r, y) {
      for (var x = 0; x < 16; x++) if (ink[r[x]]) { g.fillStyle = ink[r[x]]; g.fillRect(right ? x : 15 - x, y, 1, 1); }
    });
  }
  var meadow = document.querySelector(".meadow"), pet = document.querySelector(".pet"), body = pet.querySelector("canvas");
  var says = document.querySelector(".says"), kinds = document.querySelector(".kinds");
  var kind = PETS[0], x = 60, right = true, rest = 0, quiet = 0, said = -1;
  function place() {
    pet.style.transform = "translateX(" + (x | 0) + "px)";
    var room = meadow.clientWidth - says.offsetWidth - 8;
    says.style.transform = "translateX(" + Math.max(8, Math.min(room, x)) + "px)";
  }
  function speak() {
    var n;
    do { n = Math.random() * kind.says.length | 0; } while (n === said);
    said = n;
    says.textContent = "";
    var b = document.createElement("b");
    b.textContent = kind.pet; says.appendChild(b); says.appendChild(document.createTextNode(kind.says[n]));
    rest = quiet = performance.now() + 4500;
    animal(body, kind, 0, right); place();
  }
  function choose(k) {
    kind = k; said = -1;
    kinds.querySelectorAll("button").forEach(function (b, i) { b.setAttribute("aria-pressed", PETS[i] === k ? "true" : "false"); });
    pet.setAttribute("aria-label", "Stroke " + k.pet + " the " + k.name.toLowerCase());
    speak();
  }
  PETS.forEach(function (k) {
    var b = document.createElement("button"), c = document.createElement("canvas");
    b.type = "button"; animal(c, k, 0, true);
    b.appendChild(c); b.appendChild(document.createTextNode(k.name));
    b.addEventListener("click", function () { choose(k); });
    kinds.appendChild(b);
  });
  pet.addEventListener("click", speak);
  choose(PETS[0]);

  var before = 0;
  function tick(now) {
    requestAnimationFrame(tick);
    if (now - before < 33) return;
    var dt = Math.min(0.1, (now - before) / 1000);
    before = now;
    if (shown) draw(hero, time());
    if (quiet && now > quiet) { says.textContent = ""; quiet = 0; }
    if (now < rest) return;
    x += (right ? 1 : -1) * 34 * kind.quick * dt;
    var end = meadow.clientWidth - 96;
    if (x > end) { x = end; right = false; } else if (x < 0) { x = 0; right = true; }
    else if (Math.random() < 0.003) { right = !right; }
    else if (Math.random() < 0.004) { rest = now + 2500; animal(body, kind, 0, right); place(); return; }
    animal(body, kind, 1 + (now / 1000 * 5 * kind.quick | 0) % 2, right);
    place();
  }
  if (still) redraw(); else requestAnimationFrame(tick);

  // Copy buttons on commands.
  document.querySelectorAll("pre[data-copy]").forEach(function (pre) {
    var wrap = document.createElement("div"), b = document.createElement("button");
    wrap.className = "copy"; pre.parentNode.insertBefore(wrap, pre); wrap.appendChild(pre);
    b.type = "button"; b.textContent = "Copy";
    b.addEventListener("click", function () {
      (navigator.clipboard ? navigator.clipboard.writeText(pre.textContent.trim()) : Promise.reject())
        .then(function () { b.textContent = "Copied"; })
        .catch(function () {
          var r = document.createRange(); r.selectNodeContents(pre);
          var s = getSelection(); s.removeAllRanges(); s.addRange(r); b.textContent = "Ctrl+C";
        });
      setTimeout(function () { b.textContent = "Copy"; }, 2000);
    });
    wrap.appendChild(b);
  });
})();
