/* December only (see season.css): a string of lights under the floating menu, a little snow
   in the hero, and the Christmas theme preview on the home page. The lights are the app's
   own design (src/ui.rs, lights_strip): a green wire in swags, tilted C7 bulbs, a soft glow,
   and about one bulb in four dimmed, picked again about once a second. */
(function () {
  "use strict";
  var root = document.documentElement;
  if (root.dataset.season !== "christmas") return;
  // Moves for everyone, even with "reduce motion" on: the site owner's choice, as in smooth.js.
  var still = { matches: false };
  var NS = "http://www.w3.org/2000/svg";
  // Red, green, blue glass, and the same glass unlit (42% as bright).
  var COLORS = [["#ff4a3e", "#6b1f1a"], ["#40d670", "#1b5a2f"], ["#4a86ff", "#1f386b"]];
  var GAP = 26, TOP = 4, SAG = 4.5;
  var BULB = "M-1.7 4.4C-1.9 7.5-3.8 9.2-3.8 12C-3.8 15.6-1.6 17.6 0 17.6C1.6 17.6 3.8 15.6 3.8 12C3.8 9.2 1.9 7.5 1.7 4.4Z";
  var strings = [];
  var uid = 0;

  // ------------------------------------------------------------------ Lights
  function draw(box) {
    var w = box.clientWidth;
    if (!w) return;
    var id = "l" + (++uid);
    var n = Math.max(2, Math.floor(w / GAP));
    var step = w / n;
    var xs = [];
    for (var i = 0; i < n; i++) xs.push(step * (i + 0.5));
    var defs = COLORS.map(function (c, k) {
      return '<radialGradient id="' + id + "g" + k + '"><stop offset="0" stop-color="' + c[0] + '" stop-opacity=".42"/>' +
        '<stop offset=".45" stop-color="' + c[0] + '" stop-opacity=".15"/><stop offset="1" stop-color="' + c[0] + '" stop-opacity="0"/></radialGradient>';
    }).join("") + '<radialGradient id="' + id + 'c"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>';
    // The wire: one swag from each socket to the next, with a loose end at both sides.
    var d = "M" + (xs[0] - step / 2) + " " + TOP;
    var pts = [xs[0] - step / 2].concat(xs, [xs[n - 1] + step / 2]);
    for (var j = 1; j < pts.length; j++) {
      var a = pts[j - 1], b = pts[j], g = (b - a) * 0.3;
      d += "C" + (a + g) + " " + (TOP + SAG) + " " + (b - g) + " " + (TOP + SAG) + " " + b + " " + TOP;
    }
    var bulbs = xs.map(function (x, i) {
      var c = COLORS[i % 3];
      return '<g class="bulb" style="--c:' + c[0] + ";--d:" + c[1] + '" transform="translate(' + x.toFixed(1) + " " + TOP + ") rotate(" + (i % 2 ? 9 : -9) + ')">' +
        '<circle class="glow" cy="12" r="13" fill="url(#' + id + "g" + (i % 3) + ')"/>' +
        '<rect class="socket" x="-2.2" width="4.4" height="4.6" rx=".6"/>' +
        '<path class="glass" d="' + BULB + '"/>' +
        '<circle class="core" cy="12.5" r="4" fill="url(#' + id + 'c)"/>' +
        '<ellipse class="shine" cx="-1.5" cy="9.3" rx=".72" ry="1.62"/></g>';
    }).join("");
    box.innerHTML = '<svg xmlns="' + NS + '" width="' + w + '" height="30" viewBox="0 0 ' + w + ' 30" aria-hidden="true" focusable="false"><defs>' + defs + '</defs><path class="wire" d="' + d + '"/>' + bulbs + "</svg>";
  }

  function string(box) {
    strings.push(box);
    draw(box);
    if ("ResizeObserver" in window) {
      var last = box.clientWidth;
      new ResizeObserver(function () {
        if (Math.abs(box.clientWidth - last) < 8) return;
        last = box.clientWidth;
        draw(box);
      }).observe(box);
    }
  }

  // About one bulb in four dims, picked again every 0.9 s; nothing changes while the tab is hidden.
  setInterval(function () {
    if (still.matches || document.hidden) return;
    strings.forEach(function (box) {
      box.querySelectorAll(".bulb").forEach(function (b) { b.classList.toggle("off", Math.random() < 0.25); });
    });
  }, 900);

  var nav = document.querySelector(".nav");
  if (nav) {
    var top = document.createElement("div");
    top.className = "lights";
    nav.appendChild(top);
    string(top);
  }
  document.querySelectorAll("[data-lights]").forEach(string);

  // ------------------------------------------------------------------ Snow
  // Soft flakes falling behind the hero text at the screen's frame rate. They stop
  // when the hero is off screen or the tab is hidden.
  var hero = document.querySelector(".hero");
  if (hero) {
    var cv = document.createElement("canvas");
    cv.className = "snow";
    cv.setAttribute("aria-hidden", "true");
    hero.insertBefore(cv, hero.firstChild);
    var ctx = cv.getContext("2d"), flakes = [], W = 0, H = 0, seen = true, last = 0, raf = 0;
    var size = function () {
      var r = Math.min(devicePixelRatio || 1, 2);
      W = hero.clientWidth; H = hero.clientHeight;
      cv.width = W * r; cv.height = H * r;
      ctx.setTransform(r, 0, 0, r, 0, 0);
      var want = Math.round(Math.min(48, W / 30));
      while (flakes.length < want) flakes.push(flake(true));
      flakes.length = want;
    };
    var flake = function (anywhere) {
      return { x: Math.random() * W, y: anywhere ? Math.random() * H : -6, r: 1.1 + Math.random() * 1.9, v: 14 + Math.random() * 26, a: 0.35 + Math.random() * 0.5, p: Math.random() * 6.28 };
    };
    var tick = function (t) {
      raf = 0;
      if (!seen || document.hidden || still.matches) { if (still.matches) paintStill(); return; }
      raf = requestAnimationFrame(tick);
      var dt = Math.min((t - last) / 1000, 0.1);
      last = t;
      ctx.clearRect(0, 0, W, H);
      ctx.fillStyle = colour;
      flakes.forEach(function (f, i) {
        f.y += f.v * dt;
        f.p += dt * 0.8;
        f.x += Math.sin(f.p) * 8 * dt;
        if (f.y > H + 6) flakes[i] = f = flake(false);
        ctx.globalAlpha = f.a;
        ctx.beginPath();
        ctx.arc(f.x, f.y, f.r, 0, 6.2832);
        ctx.fill();
      });
      ctx.globalAlpha = 1;
    };
    var paintStill = function () {
      ctx.clearRect(0, 0, W, H);
      ctx.fillStyle = colour;
      flakes.forEach(function (f) { ctx.globalAlpha = f.a; ctx.beginPath(); ctx.arc(f.x, f.y, f.r, 0, 6.2832); ctx.fill(); });
      ctx.globalAlpha = 1;
    };
    var go = function () { if (!raf) raf = requestAnimationFrame(tick); };
    // The flakes' colour comes from season.css, read again only when the theme changes.
    var colour = "#fff";
    var paint = function () { colour = getComputedStyle(root).getPropertyValue("--snow").trim() || "#fff"; };
    paint();
    new MutationObserver(paint).observe(root, { attributes: true, attributeFilter: ["data-theme"] });
    size();
    go();
    if ("ResizeObserver" in window) new ResizeObserver(size).observe(hero); else addEventListener("resize", size);
    document.addEventListener("visibilitychange", go);
    new IntersectionObserver(function (e) { seen = e[0].isIntersecting; go(); }).observe(hero);
  }

  // ------------------------------------------------------------------ Theme preview
  // The candy-cane bar of the preview plays along: a second each second, round and round.
  var app = document.querySelector(".xa");
  if (app) {
    var bar = app.querySelector(".xa-bar"), now = app.querySelector(".xa-now"), btn = app.querySelector(".xa-play");
    var LEN = 154, at = 41, playing = true, visible = false;
    var mmss = function (s) { return Math.floor(s / 60) + ":" + ("0" + (s % 60)).slice(-2); };
    var show = function () {
      bar.style.setProperty("--p", (at / LEN * 100).toFixed(2) + "%");
      bar.setAttribute("aria-valuenow", at);
      bar.setAttribute("aria-valuetext", mmss(at) + " of " + mmss(LEN));
      now.textContent = mmss(at);
    };
    setInterval(function () {
      if (!playing || !visible || document.hidden) return;
      at = at >= LEN ? 0 : at + 1;
      app.classList.toggle("xa-wrap", at === 0);
      show();
    }, 1000);
    btn.addEventListener("click", function () {
      playing = !playing;
      app.classList.toggle("xa-paused", !playing);
      btn.setAttribute("aria-label", playing ? "Pause the preview" : "Play the preview");
    });
    new IntersectionObserver(function (e) { visible = e[0].isIntersecting; }).observe(app);
    show();
  }
})();
