// The Megabyte page: the start-up picture, the twelve looks and the pets.
// The colours, the animals and what they say are Megabyte's own
// (megabyte/src/look.rs, pets.rs and splash.rs on the megabyte branch);
// the animals are in pets.js.
(function () {
  "use strict";
  var PETS = window.MEGABYTE_PETS;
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
    // (the download page wears it, too)
    var all = {};
    for (var q in set) all[q] = "#" + set[q];
    try { localStorage.setItem("megabyte-colours", JSON.stringify(all)); } catch (e) { /* not kept */ }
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
  // (step 3: it bites, and the front of it is a little lower)
  function animal(canvas, k, step, right) {
    var bites = step === 3, g = canvas.getContext("2d");
    if (bites) step = 0;
    var rows = k.art.slice(0, 10).concat(k.art.slice(10 + step * 2, 12 + step * 2));
    var ink = { "#": "#2a1d2e", o: k.coat[0], s: k.coat[1], w: k.coat[2], e: "#16121c", p: "#e8798f", y: "#f5a030" };
    canvas.width = 16; canvas.height = 12;
    rows.forEach(function (r, y) {
      for (var x = 0; x < 16; x++) if (ink[r[x]]) { g.fillStyle = ink[r[x]]; g.fillRect(right ? x : 15 - x, y + (bites && x >= 8 && y < 10 ? 1 : 0), 1, 1); }
    });
  }
  function $(q) { return document.querySelector(q); }

  // --- what one hears: only after a click, never by itself --------------------------------------
  // (made by Megabyte's own voices, megabyte/src/voice.rs)
  var mute = $("#mute"), loud = true, files = {}, playing = null;
  try { loud = localStorage.getItem("megabyte-sound") !== "off"; } catch (e) { /* not kept */ }
  function file(name) {
    if (!files[name]) { files[name] = new Audio("mb/sounds/" + name + ".mp3?2"); files[name].preload = "auto"; }
    return files[name];
  }
  function hear(name) {
    if (!loud) return;
    var a = file(name);
    a.currentTime = 0;
    var p = a.play();
    if (p) p.catch(function () { /* the browser would rather not */ });
    return a;
  }
  function voice(what) {
    if (playing) playing.pause();        // one thing at a time
    playing = hear(kind.name.toLowerCase() + "-" + what + "-" + (Math.random() < 0.5 ? 1 : 2));
  }
  function ready() {        // so that nothing is late
    if (loud) ["call", "happy", "eat", "play"].forEach(function (w) { [1, 2].forEach(function (n) { file(kind.name.toLowerCase() + "-" + w + "-" + n); }); });
  }
  function muted() { mute.textContent = loud ? "Sound: on" : "Sound: off"; mute.setAttribute("aria-pressed", loud ? "true" : "false"); }
  mute.addEventListener("click", function () {
    loud = !loud; muted();
    try { localStorage.setItem("megabyte-sound", loud ? "on" : "off"); } catch (e) { /* not kept */ }
    if (loud) voice("call"); else if (playing) playing.pause();
  });
  muted();

  var meadow = $(".meadow"), pet = $(".pet"), body = $(".pet canvas"), says = $(".says"), kinds = $(".kinds");
  $("#pets").addEventListener("pointerenter", ready, { once: true });
  var ladder = $(".ladder"), ball = $(".ball"), win = $(".ledge"), up = $("#climb"), treat = $("#treat");
  // where it is: x its left side, y its feet over the lower edge; high: on the window
  var kind = PETS[0], x = 60, y = 12, right = true, rest = 0, quiet = 0, said = [], high = false;
  // what it does: "walk", "eat", "go" (to the ladder), "build", "climb", "ball"
  var does = "walk", grown = 0, goal = 0, throws = 0;
  var noisy = false, WIDE = 96, FOOT = 12;
  function ledge() { return { left: win.offsetLeft, right: win.offsetLeft + win.offsetWidth, top: meadow.clientHeight - win.offsetTop }; }
  function range() { var l = ledge(); return high ? [l.left, l.right - WIDE] : [0, meadow.clientWidth - WIDE]; }
  // Its food in front of its nose: it falls, then bite after bite is gone.
  var bowl = $(".food"), meal = 0, bitten = -1;
  function hex(c, to, f) { return css(mix(rgb(c.slice(1)), to, f)); }
  function serve(high, eaten, crumbs) {
    var g = bowl.getContext("2d"), f = kind.food, DARK = [42, 29, 46], LIGHT = [255, 255, 255];
    var ink = { "#": "#2a1d2e", o: f.c, s: hex(f.c, DARK, 0.35), w: hex(f.c, LIGHT, 0.5), g: "#5fae3c", b: "#7a4a24", e: "#16121c" };
    bowl.width = 8; bowl.height = 6;
    f.a.forEach(function (r, j) {
      for (var i = 0; i < 8; i++) if (ink[r[i]] && (right ? i : 7 - i) >= eaten) { g.fillStyle = ink[r[i]]; g.fillRect(i - (right ? eaten : -eaten), j, 1, 1); }
    });
    for (var n = 0; n < crumbs; n++) {
      var at = Math.random() * 4 | 0;
      g.fillStyle = f.c; g.fillRect(right ? at : 7 - at, 5 - (Math.random() * 4 | 0), 1, 1);
    }
    bowl.hidden = false;
    bowl.style.transform = "translate(" + (x + (right ? 90 : -42) | 0) + "px," + -(y + high | 0) + "px)";
  }
  function feed() {
    if (still || does !== "walk") { say(kind.fed); stay(); if (still) voice("eat"); return; }
    var r = range();
    if (right ? x + 90 + 48 > r[1] + WIDE : x - 42 < r[0]) right = !right;
    says.textContent = ""; quiet = 0; rest = 0; meal = 0; bitten = -1; does = "eat";
  }
  function place() {
    pet.style.transform = "translate(" + (x | 0) + "px," + -(y | 0) + "px)";
    says.style.bottom = Math.min(y + 84, meadow.clientHeight - says.offsetHeight - 4) + "px";
    var room = meadow.clientWidth - says.offsetWidth - 8;
    says.style.transform = "translateX(" + Math.max(8, Math.min(room, x)) + "px)";
  }
  function say(from) {
    var fresh = from.filter(function (t) { return said.indexOf(t) < 0; });
    var t = (fresh.length ? fresh : from)[Math.random() * (fresh.length || from.length) | 0];
    said.push(t); if (said.length > 40) said.shift();
    says.textContent = "";
    var b = document.createElement("b");
    b.textContent = kind.pet; says.appendChild(b); says.appendChild(document.createTextNode(t));
    quiet = performance.now() + 2600 + 60 * t.length;
    place();
  }
  function stay() { if (does === "walk") { rest = quiet; animal(body, kind, 0, right); } }
  function rungs(n) {
    var l = ledge(), h = l.top - FOOT;
    grown = Math.max(0, Math.min(h, n));
    ladder.hidden = grown <= 0;
    ladder.style.left = l.left - 38 + "px"; ladder.style.bottom = FOOT + "px"; ladder.style.height = grown + "px";
    return grown >= h;
  }
  function arrive(top) {
    high = top; does = "walk"; y = top ? ledge().top : FOOT;
    var r = range(); x = Math.max(r[0], Math.min(r[1], x)); right = top;
    up.textContent = top ? "Come down" : "Climb up";
    if (top) say(kind.high);
    stay(); place();
  }
  function climb(asked) {
    if (does !== "walk") return;
    noisy = asked === true;
    if (still) { x = ledge().left; arrive(!high); return; }
    say(high ? ["Coming down!", "That was nice. Back to the ground.", "Enough fresh air for now.", "Make way below!"] : kind.climbs);
    does = "go"; rest = 0;
  }
  function play() {
    if (does === "eat") return;
    say(kind.plays); voice("play");
    if (still || does !== "walk" || high) { stay(); return; }
    does = "ball"; rest = 0; throws = 3; toss();
  }
  function toss() {
    var end = meadow.clientWidth - 30;
    goal = x < end / 2 ? end * (0.7 + 0.3 * Math.random()) : end * 0.3 * Math.random();
    ball.hidden = false; ball.style.left = (goal | 0) + "px";
  }
  function choose(k) {
    if (does === "eat") { does = "walk"; bowl.hidden = true; }
    kind = k; said = [];
    kinds.querySelectorAll("button").forEach(function (b, i) { b.setAttribute("aria-pressed", PETS[i] === k ? "true" : "false"); });
    pet.setAttribute("aria-label", "Stroke " + k.pet + " the " + k.name.toLowerCase());
    treat.textContent = "Give " + k.treat;
    animal(body, kind, 0, right); say(k.says); stay();
  }
  PETS.forEach(function (k) {
    var b = document.createElement("button"), c = document.createElement("canvas");
    b.type = "button"; animal(c, k, 0, true);
    b.appendChild(c); b.appendChild(document.createTextNode(k.name));
    b.addEventListener("click", function () { choose(k); ready(); voice("call"); });
    kinds.appendChild(b);
  });
  // stroked twice, then it has something to say
  var strokes = 0;
  pet.addEventListener("click", function () { if (does === "eat") return; var talk = ++strokes % 3 === 0; say(!talk ? kind.stroked : high ? kind.high : kind.says); stay(); voice(talk ? "call" : "happy"); });
  $("#talk").addEventListener("click", function () { if (does === "eat") return; say(high && Math.random() < 0.5 ? kind.high : kind.says); stay(); voice("call"); });
  treat.addEventListener("click", feed);
  $("#ball").addEventListener("click", play);
  up.addEventListener("click", function () { climb(true); });
  choose(PETS[0]);
  window.addEventListener("resize", function () {
    if (does !== "walk") { ball.hidden = true; high = false; }
    bowl.hidden = true; does = "walk"; y = high ? ledge().top : FOOT; rungs(0);
    var r = range(); x = Math.max(r[0], Math.min(r[1], x)); place();
    up.textContent = high ? "Come down" : "Climb up";
  });

  function step(to, far) {        // true: it is there
    if (Math.abs(to - x) <= far) { x = to; return true; }
    right = to > x; x += right ? far : -far;
    return false;
  }
  var before = 0;
  function tick(now) {
    requestAnimationFrame(tick);
    if (now - before < 33) return;
    var dt = Math.min(0.1, (now - before) / 1000), pace = Math.max(0.6, kind.quick), foot = ledge().left - 38 + 14 - WIDE / 2;
    before = now;
    if (shown) draw(hero, time());
    if (quiet && now > quiet) { says.textContent = ""; quiet = 0; }
    // (a ladder nobody needs any more)
    if (does === "walk" && grown > 0) rungs(grown - 400 * dt);
    if (does === "walk" && now < rest) return;
    var feet = 1 + (now / 1000 * 5 * pace | 0) % 2;
    if (does === "eat") {
      // half a second it falls, then four bites
      meal += dt;
      var part = Math.floor((meal - 0.5) / 0.22);
      feet = part >= 0 && part % 2 ? 3 : 0;
      if (part >= 9) { bowl.hidden = true; does = "walk"; say(kind.fed); stay(); return; }
      if (part >= 0 && bitten < 0) voice("eat");
      if (part < 0) serve(260 * (1 - meal / 0.5) * (1 - meal / 0.5), 0, 0);
      else if (part !== bitten) { bitten = part; serve(0, Math.ceil(part / 2) * 2, part % 2 ? 4 : 0); }
    } else if (does === "go") {
      if (step(high ? ledge().left : Math.max(0, foot), 60 * pace * dt)) { does = "build"; right = !high; }
    } else if (does === "build") {
      feet = 0;
      if (rungs(grown + 260 * dt)) { does = "climb"; x = foot; if (noisy) hear("wood"); }
    } else if (does === "climb") {
      var rung = y / 14 | 0;
      y += (high ? -1 : 1) * 46 * pace * dt;
      if (noisy && (y / 14 | 0) !== rung) hear("step");
      if (!high && y >= ledge().top) { x = ledge().left; arrive(true); return; }
      if (high && y <= FOOT) { arrive(false); return; }
    } else if (does === "ball") {
      if (step(goal - WIDE / 2 + 15, 190 * pace * dt)) {
        hear("ball");
        if (--throws) toss(); else { ball.hidden = true; does = "walk"; say(kind.plays); stay(); }
      }
    } else {
      var r = range(), dice = Math.random();
      x += (right ? 1 : -1) * 34 * kind.quick * dt;
      if (x > r[1]) { x = r[1]; right = false; } else if (x < r[0]) { x = r[0]; right = true; }
      else if (dice < 0.003) right = !right;
      else if (dice < 0.007) { rest = now + 2500; feet = 0; }
      else if (dice < 0.0095) climb();
    }
    animal(body, kind, feet, right);
    place();
  }
  if (still) redraw(); else requestAnimationFrame(tick);

  // --- the living valley: a picture for every second hour of a day in each season ----------------
  var day = $("#day"), hour = $("#hour"), seasons = $("#seasons");
  var SEASONS = ["spring", "summer", "autumn", "winter"], month = new Date().getMonth(), season = SEASONS[Math.floor(((month + 10) % 12) / 3)];
  function show() {
    var h = hour.value * 2, two = (h < 10 ? "0" : "") + h;
    $("#clock").textContent = two + ":00";
    hour.setAttribute("aria-valuetext", two + ":00");
    day.src = "mb/day/" + season + "-" + two + ".webp";
    day.alt = "The living valley in " + season + " at " + two + ":00";
    seasons.querySelectorAll("button").forEach(function (b) { b.setAttribute("aria-pressed", b.value === season ? "true" : "false"); });
  }
  // (all of a day at once, so that nothing jumps while one pulls)
  var had = {};
  function fetchDay() {
    if (had[season]) return;
    had[season] = [];
    for (var h = 0; h < 24; h += 2) { var i = new Image(); i.src = "mb/day/" + season + "-" + (h < 10 ? "0" : "") + h + ".webp"; had[season].push(i); }
  }
  SEASONS.forEach(function (s) {
    var b = document.createElement("button");
    b.type = "button"; b.className = "btn"; b.value = s; b.textContent = s.charAt(0).toUpperCase() + s.slice(1);
    b.addEventListener("click", function () { season = s; fetchDay(); show(); });
    seasons.appendChild(b);
  });
  hour.value = Math.floor(new Date().getHours() / 2);
  hour.addEventListener("input", function () { fetchDay(); show(); });
  $("#valley").addEventListener("pointerenter", fetchDay, { once: true });
  show();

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
