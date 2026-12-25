// Megabyte's download page: the files of its newest release, from GitHub, and
// the colours chosen on the other page.
(function () {
  "use strict";
  var LOOKS = "https://api.github.com/repos/jgm240/kilobyte/releases?per_page=30";
  var KINDS = [
    [/-amd64\.iso$/, "64-bit PC, ISO"], [/-amd64-usb\.img$/, "64-bit PC, USB stick"],
    [/-i386\.iso$/, "32-bit PC, ISO"], [/-i386-usb\.img$/, "32-bit PC, USB stick"],
    [/-arm64-apple\.iso$/, "M1 or M2 Mac, an experiment"]
  ];
  var TELL = {
    amd64: [[/-amd64\.iso$/, "Take this one"], [/-amd64-usb\.img$/, "Another way: image for UEFI PCs"]],
    i386: [[/-i386\.iso$/, "Take this one"], [/-i386-usb\.img$/, "Another way: image for UEFI PCs"]],
    vm: [[/-amd64\.iso$/, "Take this one"]],
    mac: [[/-arm64-apple\.iso$/, "An experiment, not yet tried on a real Mac"]]
  };
  var HOW = {
    amd64: "The ISO starts PCs with BIOS and with UEFI. <a href=\"#stick\">Write it to a USB stick</a>, or burn it to a DVD.",
    i386: "For PCs whose processor knows only 32 bits. <a href=\"#stick\">Write it to a USB stick</a>, or burn it to a DVD.",
    vm: "In QEMU, VirtualBox or UTM, make a new Linux machine with 2 GB of memory or more and put the ISO in as its disc.",
    mac: "This is not for a Mac you need. Read <a href=\"#mac\">how it is installed</a> before you begin: it starts in macOS, not with the stick."
  };
  var answer = document.getElementById("answer"), list = document.getElementById("list"), files = null, chosen = "amd64";
  function esc(s) { return String(s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  function size(n) { return n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : Math.round(n / 1e6) + " MB"; }
  function find(rx) { return (files || []).filter(function (a) { return rx.test(a.name); })[0]; }
  function show(id) {
    chosen = id;
    document.querySelectorAll(".picks button").forEach(function (b) { b.setAttribute("aria-pressed", b.getAttribute("data-pc") === id ? "true" : "false"); });
    if (!files) return;
    var h = "";
    TELL[id].forEach(function (t, i) {
      var a = find(t[0]);
      if (a) h += '<a class="btn' + (i ? "" : " go") + '" href="' + esc(a.browser_download_url) + '">' + (i ? "" : "Download ") + esc(a.name) + "</a><p>" + esc(t[1]) + ": " + size(a.size) + "</p>";
    });
    answer.innerHTML = (h || "<p>There is no file for this one yet.</p>") + "<p>" + HOW[id] + "</p>";
  }
  document.querySelectorAll(".picks button").forEach(function (b) { b.addEventListener("click", function () { show(b.getAttribute("data-pc")); }); });
  // an old computer gets the old one's file
  show(/i[3-6]86|WOW64/.test(navigator.userAgent) && !/x86_64|Win64/.test(navigator.userAgent) ? "i386" : "amd64");
  function none() {
    files = [];
    answer.innerHTML = '<p>GitHub does not answer here just now. Its <a href="https://github.com/jgm240/kilobyte/releases">release page</a> has every file: look for Megabyte.</p>';
    list.innerHTML = '<li><a href="https://github.com/jgm240/kilobyte/releases">All releases, on GitHub</a></li>';
  }
  fetch(LOOKS).then(function (r) { if (!r.ok) throw new Error(r.status); return r.json(); }).then(function (all) {
    var r = all.filter(function (r) { return !r.draft && !r.prerelease && r.tag_name.indexOf("megabyte-v") === 0; })[0];
    if (!r) return none();
    // (the one for M1 and M2 Macs has a release of its own, as an experiment)
    var m = all.filter(function (r) { return !r.draft && r.tag_name.indexOf("megabyte-mac-") === 0; })[0];
    files = r.assets.concat(m ? m.assets : []);
    document.getElementById("release").textContent = (r.name || r.tag_name) + ", from " + new Date(r.published_at).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" }) + ".";
    list.innerHTML = KINDS.map(function (k) { var a = find(k[0]); return a ? '<li><a href="' + esc(a.browser_download_url) + '">' + esc(a.name) + "</a><span>" + esc(k[1]) + ", " + size(a.size) + "</span></li>" : ""; }).join("");
    show(chosen);
  }).catch(none);

  // The look that was chosen on the first page.
  try {
    var css = JSON.parse(localStorage.getItem("megabyte-colours") || "{}");
    for (var k in css) if (/^--[a-z-]+$/.test(k) && /^#[0-9a-f]{6}$/i.test(css[k])) document.documentElement.style.setProperty(k, css[k]);
  } catch (e) { /* private window */ }

  document.querySelectorAll("pre[data-copy]").forEach(function (pre) {
    var wrap = document.createElement("div"), b = document.createElement("button");
    wrap.className = "copy"; pre.parentNode.insertBefore(wrap, pre); wrap.appendChild(pre);
    b.type = "button"; b.textContent = "Copy";
    b.addEventListener("click", function () {
      (navigator.clipboard ? navigator.clipboard.writeText(pre.textContent.trim()) : Promise.reject())
        .then(function () { b.textContent = "Copied"; })
        .catch(function () { var r = document.createRange(); r.selectNodeContents(pre); var s = getSelection(); s.removeAllRanges(); s.addRange(r); b.textContent = "Ctrl+C"; });
      setTimeout(function () { b.textContent = "Copy"; }, 2000);
    });
    wrap.appendChild(b);
  });
})();
