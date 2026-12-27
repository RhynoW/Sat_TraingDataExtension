/* Rust 單機版兒童版太空小遊戲 /game1～/game4 的外框（對應線上版 game_core.js 的單一遊戲模式）：
 * 建立 Cesium 地球與 window.SDG（與 games.js 相同介面：viewer、status、fmt、tw、icrf、tab），
 * 再從 /ext/ 依序載入該遊戲的程式與共用的 game_kids.js。
 * 語言：中／EN／日／BM，存在 localStorage（game_lang，與 /games 共用）；兒童版文字由 game_kids.js 處理，
 * 這裡只用碎片連鎖字典（games_debris_i18n.js）翻譯「大人模式」面板，馬來文沒有字典時維持中文。 */
(function () {
  "use strict";
  var $ = function (id) { return document.getElementById(id); };
  var TW = 8 * 3600e3, ONLY = window.GAME_ONLY;
  var LANG = "zh";
  try { LANG = localStorage.getItem("game_lang") || (window.SITE_LANG_DEFAULT || "zh"); } catch (e) { /* 私密模式 */ }
  if (["zh", "en", "ja", "ms"].indexOf(LANG) < 0) LANG = "zh";
  window.SDG_LANG = LANG;
  var on = document.querySelector('#nav a[data-n="' + window.GAME_N + '"]');
  if (on) on.classList.add("on");

  function tr(s) {
    if (LANG === "zh") return s;
    var d = window.SDG_I18N && window.SDG_I18N[LANG];
    return (d && d[s]) || s;
  }
  var DYN = { "d-res": 1, "d-ev": 1, "d-ach": 1, "d-cards": 1, "d-compare": 1, "d-mission-res": 1, "d-mission-card": 1,
    "d-legend": 1, "d-kind-note": 1, "d-tpl-note": 1, "status": 1, "t-now-label": 1 };
  function translateDom(root) {
    (function walk(el) {
      if (el.nodeType === 1) {
        if (el.id && DYN[el.id]) return;
        if (el.tagName === "SCRIPT" || el.tagName === "STYLE") return;
        ["title", "placeholder"].forEach(function (a) {
          if (!el.hasAttribute(a)) return;
          var k = "zh" + a;
          if (el.dataset[k] == null) el.dataset[k] = el.getAttribute(a);
          el.setAttribute(a, tr(el.dataset[k]));
        });
        if (el.tagName === "OPTION" && el.dataset.dyn) return;
        for (var c = el.firstChild; c; c = c.nextSibling) walk(c);
      } else if (el.nodeType === 3) {
        if (el._zh == null) { if (!el.nodeValue.trim()) return; el._zh = el.nodeValue; }
        var raw = el._zh, core = raw.trim();
        el.nodeValue = raw.replace(core, tr(core));
      }
    })(root);
  }
  function setLang(l) {
    LANG = window.SDG_LANG = l;
    try { localStorage.setItem("game_lang", l); } catch (e) { /* 略 */ }
    document.querySelectorAll(".lang-btn").forEach(function (b) { b.classList.toggle("active", b.dataset.lang === l); });
    if ($("adult")) translateDom($("adult"));
    if (window.KID_RELANG) window.KID_RELANG(l);
    var H = window.SDG_DEBRIS;
    if (H && H.relangGame) H.relangGame();
    if (H && H.relang) H.relang();
  }
  document.querySelectorAll(".lang-btn").forEach(function (b) { b.onclick = function () { setLang(b.dataset.lang); }; });
  setLang(LANG);

  function pad(n) { return (n < 10 ? "0" : "") + n; }
  function tw(d, sec) {
    var t = new Date(d.getTime() + TW);
    return t.getUTCFullYear() + "-" + pad(t.getUTCMonth() + 1) + "-" + pad(t.getUTCDate()) + " " +
      pad(t.getUTCHours()) + ":" + pad(t.getUTCMinutes()) + (sec ? ":" + pad(t.getUTCSeconds()) : "");
  }
  function fmt(x, n) { return Number(x).toLocaleString("en-US", { maximumFractionDigits: n || 0, minimumFractionDigits: n || 0 }); }
  function status(s) { $("status").textContent = s || ""; }
  function loadScript(src) {
    return new Promise(function (ok, no) {
      var s = document.createElement("script"); s.src = src; s.onload = ok; s.onerror = function () { no(new Error(src)); };
      document.body.appendChild(s);
    });
  }

  if ($("loading")) $("loading").remove();
  // 底圖與 /games 相同：本機地球貼圖（不需網路）
  var viewer = new Cesium.Viewer("cesium", {
    baseLayer: new Cesium.ImageryLayer(new Cesium.SingleTileImageryProvider({
      url: "/api/globe_texture/default", rectangle: Cesium.Rectangle.fromDegrees(-180, -90, 180, 90),
    })),
    terrainProvider: new Cesium.EllipsoidTerrainProvider(),
    baseLayerPicker: false, geocoder: false, homeButton: false, sceneModePicker: false,
    navigationHelpButton: false, animation: false, timeline: true, infoBox: false, selectionIndicator: false,
    fullscreenButton: false,
  });
  viewer.cesiumWidget.creditContainer.style.display = "none";
  viewer.scene.globe.enableLighting = true;
  viewer.camera.frustum.far = 1e11;
  var clk = viewer.clock;
  clk.multiplier = 3600; clk.shouldAnimate = true;
  $("t-speed").value = "3600";
  viewer.timeline.makeLabel = function (jd) { return tw(Cesium.JulianDate.toDate(jd)); };
  $("t-speed").onchange = function () {
    if (!this.value) return;
    clk.multiplier = +this.value; clk.clockRange = Cesium.ClockRange.UNBOUNDED; clk.shouldAnimate = true; $("t-play").textContent = "⏸";
  };
  $("t-play").onclick = function () { clk.shouldAnimate = !clk.shouldAnimate; this.textContent = clk.shouldAnimate ? "⏸" : "▶"; };
  setInterval(function () { $("t-now-label").textContent = tw(Cesium.JulianDate.toDate(clk.currentTime), true); }, 250);
  function icrf(jd, res) { return Cesium.Transforms.computeIcrfToFixedMatrix(jd, res) || Cesium.Transforms.computeTemeToPseudoFixedMatrix(jd, res); }
  window.SDG = { viewer: viewer, status: status, tw: tw, fmt: fmt, icrf: icrf, tab: function () { return ONLY; } };

  var v = "?v=" + (window.GAME_BUILD || "1");
  var list = { astro: ["games_astro.js"], collide: ["games_collide.js"], mega: ["games_mega.js"],
    debris: ["games_debris_i18n.js", "games_debris.js", "games_debris_game.js"] }[ONLY] || [];
  list.concat(["game_kids.js"]).reduce(function (p, f) { return p.then(function () { return loadScript("/ext/" + f + v); }); }, Promise.resolve())
    .then(function () {
      setLang(LANG);
      document.dispatchEvent(new CustomEvent("sdg-tab", { detail: ONLY }));
    })
    .catch(function (e) { status("載入失敗：" + e.message); });
})();
