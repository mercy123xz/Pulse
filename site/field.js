/* The sound field: thousands of thin vertical lines, an equalizer stretched into a landscape,
   behind the hero. One WebGL pass per frame (each line is worked out in
   the fragment shader, nothing per line on the CPU), so it holds the screen's frame rate.
   The pointer swells the lines under it and sends ripples out; scrolling past the hero
   flattens it. It draws only while on screen; reduce motion gets one still frame, and a
   browser without WebGL keeps the plain background. */
(function () {
  "use strict";
  var root = document.documentElement;
  var still = matchMedia("(prefers-reduced-motion: reduce)");
  var FRAG = [
    "precision mediump float;",
    "uniform vec2 uRes; uniform float uTime, uDpr, uFlat, uAlpha, uBase, uScale, uQuietLeft;",
    "uniform vec2 uMouse; uniform vec3 uRip[4]; uniform vec3 uInk, uAccent;",
    "void main() {",
    "  vec2 p = gl_FragCoord.xy;",
    "  if (abs(p.y - uBase) > uScale + 2.0) discard;",
    "  float gap = 6.0 * uDpr;",
    "  float cx = (floor(p.x / gap) + 0.5) * gap;",
    "  float line = 1.0 - smoothstep(0.45 * uDpr, 0.45 * uDpr + 1.0, abs(p.x - cx));",
    "  if (line <= 0.0) discard;",
    "  float u = cx / uRes.x, t = uTime;",
    // The landscape: three slow waves, a little noise from a fourth.
    "  float a = 0.16 + 0.09 * sin(u * 5.0 + t * 0.32) + 0.06 * sin(u * 12.0 - t * 0.55) + 0.035 * sin(u * 31.0 + t * 1.05 + sin(t * 0.27) * 2.0);",
    "  a *= mix(1.0 - uQuietLeft, 1.0, smoothstep(0.05, 0.55, u));",
    "  float swell = 0.0;",
    "  if (uMouse.x >= 0.0) { float d = (cx - uMouse.x) / uRes.x; swell = 0.2 * exp(-d * d * 70.0); }",
    "  float rip = 0.0;",
    "  for (int i = 0; i < 4; i++) {",
    "    float age = t - uRip[i].z;",
    "    if (age < 0.0 || age > 2.6) continue;",
    "    float d = length(vec2(cx - uRip[i].x, uBase - uRip[i].y)) / uRes.y;",
    "    rip += 0.11 * exp(-pow((d - age * 0.6) * 8.0, 2.0)) * (1.0 - age / 2.6);",
    "  }",
    "  float h = (a + swell + rip) / 0.62 * uScale * (1.0 - uFlat * 0.93);",
    "  float dy = abs(p.y - uBase);",
    "  float body = 1.0 - smoothstep(h - uDpr, h + uDpr, dy);",
    "  float glow = mix(1.0, 0.18, clamp(dy / max(h, 1.0), 0.0, 1.0));",
    "  float edge = smoothstep(0.0, 0.08, u) * smoothstep(1.0, 0.92, u);",
    "  float al = line * body * glow * edge * uAlpha;",
    "  float core = 1.0 - clamp(dy / max(h, 1.0), 0.0, 1.0);",
    "  vec3 c = mix(uInk, uAccent, clamp(0.45 * core * core + swell * 3.5 + rip * 5.0, 0.0, 0.9));",
    "  gl_FragColor = vec4(c * al, al);",
    "}"
  ].join("\n");
  var VERT = "attribute vec2 a; void main() { gl_Position = vec4(a, 0.0, 1.0); }";

  // CSS colour (#rgb, #rrggbb or rgb()) as 0..1 numbers.
  function rgb(css) {
    css = css.trim();
    var m = css.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
    if (m) {
      var h = m[1].length === 3 ? m[1].replace(/./g, "$&$&") : m[1];
      return [0, 2, 4].map(function (i) { return parseInt(h.substr(i, 2), 16) / 255; });
    }
    m = css.match(/(\d+(\.\d+)?)/g);
    return m ? m.slice(0, 3).map(function (v) { return v / 255; }) : [1, 1, 1];
  }

  function field(host, opts) {
    var cv = document.createElement("canvas");
    cv.className = "field";
    cv.setAttribute("aria-hidden", "true");
    host.insertBefore(cv, host.firstChild);
    var gl = cv.getContext("webgl", { alpha: true, premultipliedAlpha: true, antialias: false, powerPreference: "low-power" });
    if (!gl) { cv.remove(); return; }
    var prog = gl.createProgram();
    [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]].forEach(function (s) {
      var sh = gl.createShader(s[0]);
      gl.shaderSource(sh, s[1]);
      gl.compileShader(sh);
      gl.attachShader(prog, sh);
    });
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) { cv.remove(); return; }
    gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    var U = {};
    ["uRes", "uTime", "uDpr", "uFlat", "uAlpha", "uBase", "uScale", "uQuietLeft", "uMouse", "uRip", "uInk", "uAccent"].forEach(function (n) { U[n] = gl.getUniformLocation(prog, n); });

    var dpr = 1, W = 0, H = 0, mouse = [-1, -1], rips = [0, 0, -9, 0, 0, -9, 0, 0, -9, 0, 0, -9], ri = 0, lastRip = 0;
    var start = performance.now(), visible = true, raf = 0;
    var colours = function () {
      var s = getComputedStyle(root);
      var light = root.dataset.theme === "light";
      gl.uniform3fv(U.uInk, rgb(s.getPropertyValue("--text") || "#ededf1"));
      gl.uniform3fv(U.uAccent, rgb(s.getPropertyValue("--accent-soft") || "#a78bfa"));
      gl.uniform1f(U.uAlpha, (light ? 0.5 : 0.62) * opts.strength);
      draw();
    };
    var size = function () {
      dpr = Math.min(devicePixelRatio || 1, 2);
      W = host.clientWidth; H = host.clientHeight;
      cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr);
      gl.viewport(0, 0, cv.width, cv.height);
      gl.uniform2f(U.uRes, cv.width, cv.height);
      gl.uniform1f(U.uDpr, dpr);
      // The horizon runs through the middle of the free band between two parts of the
      // host, and the lines never grow past it, so no text has lines behind it.
      var r = host.getBoundingClientRect(), a = opts.above.getBoundingClientRect(), b = opts.below.getBoundingClientRect();
      var gap = Math.max(b.top - a.bottom, 40);
      gl.uniform1f(U.uBase, (r.bottom - (a.bottom + gap / 2)) * dpr);
      gl.uniform1f(U.uScale, gap / 2 * 0.92 * dpr);
      draw();
    };
    var flat = function () {
      if (!opts.flatten) return 0;
      var r = host.getBoundingClientRect();
      return Math.min(1, Math.max(0, -r.top / Math.max(r.height * 0.8, 1)));
    };
    var t = function () { return still.matches ? 8 : (performance.now() - start) / 1000; };
    function draw() {
      gl.uniform1f(U.uTime, t());
      gl.uniform1f(U.uFlat, flat());
      gl.uniform2fv(U.uMouse, mouse);
      gl.uniform3fv(U.uRip, rips);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
    var frame = function () {
      raf = 0;
      if (!visible || still.matches) return;
      draw();
      raf = requestAnimationFrame(frame);
    };
    var go = function () { if (!raf && visible && !still.matches) raf = requestAnimationFrame(frame); else if (still.matches) draw(); };

    gl.uniform1f(U.uQuietLeft, opts.quietLeft);
    size();
    colours();
    new MutationObserver(colours).observe(root, { attributes: true, attributeFilter: ["data-theme", "data-season"] });
    if ("ResizeObserver" in window) new ResizeObserver(size).observe(host); else addEventListener("resize", size);
    new IntersectionObserver(function (e) { visible = e[0].isIntersecting; go(); }).observe(host);
    still.addEventListener && still.addEventListener("change", go);
    addEventListener("scroll", function () { if (still.matches) draw(); }, { passive: true });
    host.addEventListener("pointermove", function (e) {
      if (still.matches || e.pointerType === "touch") return;
      var r = host.getBoundingClientRect();
      mouse = [(e.clientX - r.left) * dpr, (r.bottom - e.clientY) * dpr];
      var now = t();
      if (now - lastRip > 0.35) {
        lastRip = now;
        rips[ri * 3] = mouse[0]; rips[ri * 3 + 1] = mouse[1]; rips[ri * 3 + 2] = now;
        ri = (ri + 1) % 4;
      }
    });
    host.addEventListener("pointerleave", function () { mouse = [-1, -1]; });
    cv.classList.add("on");
    go();
  }

  var hero = document.querySelector(".hero");
  var above = hero && hero.querySelector(".hero-ed"), below = hero && hero.querySelector(".facts");
  if (above && below) field(hero, { above: above, below: below, quietLeft: 0.35, strength: 1, flatten: true });
})();
