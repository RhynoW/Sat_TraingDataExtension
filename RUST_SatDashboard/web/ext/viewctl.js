/* 地球畫面視角控制（Rust 單機版，所有 Cesium 頁共用；standalone_ext.js 自動載入）
 * - Zoom 微調：＋／−每次 2%（按住 Shift 10%）；高度、經緯度、方位角、俯角可直接輸入數值後套用。
 * - 視角記憶：每頁可存多組具名視角（存在瀏覽器 localStorage，可匯出／匯入 JSON 給其他電腦）；可指定「開頁自動套用」。
 * - 視角鎖定：停用滑鼠／觸控操作；程式自動移動（點衛星飛過去、重新模擬後歸位）也會被拉回鎖定的視角，畫面每次都一樣。
 * 找 viewer：window.ATRDC_VIEWER（單機版自有頁）、window.__cesiumViewer（地球儀）、全域變數 viewer；
 * 都沒有時（同步自 Python 版、viewer 是區域變數的頁面）掛 Scene.prototype.render，取正在繪製的最大畫面包成同介面的物件。遊戲頁不掛。 */
(function () {
  "use strict";
  if (window.__VIEWCTL__) return;
  window.__VIEWCTL__ = true;
  if (/^\/(games|game\d)/.test(location.pathname)) return;

  var KEY = "atrdc_views_v1", FORMAT = "atrdc-views";
  var page = location.pathname.replace(/\/+$/, "") || "/";
  var V = null, box = null, guard = false, lockedView = null;

  function load() { try { return JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { return {}; } }
  function save(all) { try { localStorage.setItem(KEY, JSON.stringify(all)); } catch (e) {} }
  function pageData() { var a = load(); var d = a[page] || {}; d.views = d.views || []; return d; }
  function setPage(d) { var a = load(); a[page] = d; save(a); }
  function esc(s) { return String(s == null ? "" : s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  var D = function (r) { return Cesium.Math.toDegrees(r); }, R = function (d) { return Cesium.Math.toRadians(d); };
  function modeKey() { var m = V.scene.mode; return m === Cesium.SceneMode.SCENE2D ? "2d" : m === Cesium.SceneMode.COLUMBUS_VIEW ? "cv" : "3d"; }

  function current() {
    var c = V.camera, g = c.positionCartographic;
    var h = g.height;
    if (V.scene.mode === Cesium.SceneMode.SCENE2D && c.frustum && c.frustum.right != null) h = c.frustum.right - c.frustum.left;   // 2D：高度＝畫面寬度
    return { lon: +D(g.longitude).toFixed(6), lat: +D(g.latitude).toFixed(6), h: Math.round(h), heading: +D(c.heading).toFixed(3),
             pitch: +D(c.pitch).toFixed(3), roll: +D(c.roll).toFixed(3), mode: modeKey() };
  }
  function apply(v, cb) {
    if (!v) return;
    var go = function () {
      guard = true;
      V.trackedEntity = undefined;
      var dest = Cesium.Cartesian3.fromDegrees(v.lon, v.lat, Math.max(1, v.h));
      if (V.scene.mode === Cesium.SceneMode.SCENE2D) {
        V.camera.setView({ destination: dest });
      } else {
        V.camera.setView({ destination: dest, orientation: { heading: R(v.heading || 0), pitch: R(v.pitch == null ? -90 : v.pitch), roll: R(v.roll || 0) } });
      }
      setTimeout(function () { guard = false; }, 50);
      showNums();
      if (cb) cb();
    };
    var want = v.mode === "2d" ? Cesium.SceneMode.SCENE2D : v.mode === "cv" ? Cesium.SceneMode.COLUMBUS_VIEW : v.mode === "3d" ? Cesium.SceneMode.SCENE3D : null;
    if (want != null && V.scene.mode !== want) {
      var done = function () { V.scene.morphComplete.removeEventListener(done); setTimeout(go, 30); };
      V.scene.morphComplete.addEventListener(done);
      if (want === Cesium.SceneMode.SCENE2D) V.scene.morphTo2D(0); else if (want === Cesium.SceneMode.COLUMBUS_VIEW) V.scene.morphToColumbusView(0); else V.scene.morphTo3D(0);
    } else go();
  }
  function same(a, b) {
    if (!a || !b) return false;
    var tol = Math.max(1, a.h * 0.002);
    return Math.abs(a.lon - b.lon) * 111e3 * Math.cos(R(a.lat)) < tol * 2 && Math.abs(a.lat - b.lat) * 111e3 < tol * 2 &&
      Math.abs(a.h - b.h) < tol * 2 && (a.mode === "2d" || (Math.abs(a.heading - b.heading) < 0.2 && Math.abs(a.pitch - b.pitch) < 0.2));
  }

  // ── 微調 ──
  function zoom(frac) {
    if (lockedView) return;
    var v = current();
    v.h = Math.max(10, Math.round(v.h * (1 - frac)));
    apply(v);
  }

  // ── 鎖定 ──
  function setLock(on, silent) {
    var d = pageData();
    lockedView = on ? current() : null;
    d.locked = on ? lockedView : null;
    setPage(d);
    var ctl = V.scene.screenSpaceCameraController;
    ctl.enableInputs = !on;
    if (box) {
      box.classList.toggle("locked", on);
      box.querySelector("[data-a=lock]").textContent = on ? "🔒 已鎖定" : "🔓 鎖定視角";
      [].forEach.call(box.querySelectorAll("[data-z]"), function (b) { b.disabled = on; });
    }
    if (!silent) note(on ? "視角已鎖定：滑鼠操作停用，自動移動也會拉回這個畫面。" : "已解除鎖定。");
  }

  // ── 介面 ──
  var css = ".vc-box{position:absolute;top:6px;left:50%;transform:translateX(-50%);z-index:30;font:12px 'Microsoft JhengHei','Noto Sans TC',sans-serif;color:#c9d1d9}" +
    ".vc-box .vc-tog{background:rgba(1,4,9,.82);color:#e6edf3;border:1px solid #30363d;border-radius:6px;padding:3px 8px;cursor:pointer}" +
    ".vc-box .vc-row1{display:flex;gap:3px;align-items:center}" +
    ".vc-box .vc-panel{display:none;margin-top:4px;background:rgba(1,4,9,.9);border:1px solid #30363d;border-radius:8px;padding:8px;width:292px}" +
    ".vc-box.open .vc-panel{display:block}" +
    ".vc-box button{background:#21262d;color:#e6edf3;border:1px solid #30363d;border-radius:5px;padding:2px 7px;cursor:pointer;font:inherit}" +
    ".vc-box button:hover{border-color:#58a6ff}.vc-box button:disabled{opacity:.4;cursor:default}" +
    ".vc-box input,.vc-box select{background:#0d1117;color:#e6edf3;border:1px solid #30363d;border-radius:5px;padding:2px 4px;font:inherit}" +
    ".vc-box .vc-g{display:grid;grid-template-columns:52px 1fr 52px 1fr;gap:3px 5px;align-items:center;margin:6px 0}" +
    ".vc-box .vc-g label{color:#8b949e;text-align:right}.vc-box .vc-g input{width:100%}" +
    ".vc-box .vc-l{display:flex;gap:4px;align-items:center;margin-top:5px;flex-wrap:wrap}" +
    ".vc-box .vc-note{color:#8b949e;font-size:11px;margin-top:5px;min-height:14px}" +
    ".vc-box.locked .vc-tog{border-color:#f2a73b;color:#f2a73b}";
  function note(m) { var n = box && box.querySelector(".vc-note"); if (n) n.textContent = m || ""; }
  function showNums() {
    if (!box || !box.classList.contains("open")) return;
    var v = current();
    ["lon", "lat", "heading", "pitch"].forEach(function (k) { var el = box.querySelector("[data-f=" + k + "]"); if (document.activeElement !== el) el.value = v[k]; });
    var hk = box.querySelector("[data-f=h]"); if (document.activeElement !== hk) hk.value = (v.h / 1000).toFixed(3);
  }
  function renderList() {
    var d = pageData(), sel = box.querySelector("[data-f=views]");
    sel.innerHTML = '<option value="">— 已存視角（' + d.views.length + "）—</option>" + d.views.map(function (v, i) {
      return '<option value="' + i + '">' + esc(v.name) + (d.def === v.name ? " ★" : "") + "</option>";
    }).join("");
  }
  function build() {
    var st = document.createElement("style"); st.textContent = css; document.head.appendChild(st);
    box = document.createElement("div");
    box.className = "vc-box";
    box.innerHTML =
      '<div class="vc-row1"><button class="vc-tog" data-a="tog" title="視角控制：Zoom 微調、儲存／鎖定視角">🎥 視角</button>' +
      '<button data-z="-1" title="拉遠 2%（Shift：10%）">−</button><button data-z="1" title="拉近 2%（Shift：10%）">＋</button></div>' +
      '<div class="vc-panel">' +
      '<div class="vc-g"><label>經度°</label><input data-f="lon" type="number" step="0.0001"><label>緯度°</label><input data-f="lat" type="number" step="0.0001">' +
      '<label>高度 km</label><input data-f="h" type="number" step="1" min="0.01"><label>方位°</label><input data-f="heading" type="number" step="1">' +
      '<label>俯角°</label><input data-f="pitch" type="number" step="1" min="-90" max="0"><span></span><button data-a="set" data-z="0">套用數值</button></div>' +
      '<div class="vc-l"><select data-f="views" style="flex:1"></select><button data-a="go">前往</button><button data-a="del" title="刪除選取的視角">✕</button></div>' +
      '<div class="vc-l"><button data-a="save">💾 存目前視角</button><button data-a="def" title="開啟此頁時自動套用選取的視角（再按一次取消）">★ 開頁套用</button>' +
      '<button data-a="lock">🔓 鎖定視角</button></div>' +
      '<div class="vc-l"><button data-a="out">⬇ 匯出</button><button data-a="in">⬆ 匯入</button><input type="file" accept=".json" data-f="file" style="display:none">' +
      '<span style="color:#8b949e;font-size:11px">（2D 模式的高度＝畫面寬度）</span></div>' +
      '<div class="vc-note"></div></div>';
    var host = V.container || document.body;
    if (getComputedStyle(host).position === "static") host.style.position = "relative";
    host.appendChild(box);
    box.addEventListener("click", function (e) {
      var b = e.target.closest("button"); if (!b) return;
      if (b.dataset.z && b.dataset.z !== "0") { zoom((e.shiftKey ? 0.10 : 0.02) * +b.dataset.z); return; }
      var a = b.dataset.a, d = pageData(), i = box.querySelector("[data-f=views]").value;
      if (a === "tog") { box.classList.toggle("open"); renderList(); showNums(); }
      else if (a === "set") {
        var g = function (k) { return parseFloat(box.querySelector("[data-f=" + k + "]").value); };
        var v = current(); v.lon = g("lon"); v.lat = g("lat"); v.h = g("h") * 1000; v.heading = g("heading"); v.pitch = g("pitch");
        if (![v.lon, v.lat, v.h, v.heading, v.pitch].every(isFinite) || Math.abs(v.lat) > 90 || v.h <= 0) { note("數值不正確"); return; }
        apply(v); note("已套用數值。");
      } else if (a === "save") {
        var name = prompt("視角名稱（同名會覆蓋）：", "視角 " + (d.views.length + 1));
        if (!name) return;
        name = name.trim().slice(0, 40);
        var v2 = current(); v2.name = name; v2.saved_at = new Date().toISOString();
        d.views = d.views.filter(function (x) { return x.name !== name; }).concat([v2]);
        setPage(d); renderList(); note("已存「" + name + "」。");
      } else if (a === "go") {
        if (i === "") { note("請先選一個視角"); return; }
        var wasLocked = !!lockedView;
        if (wasLocked) setLock(false, true);
        apply(d.views[+i], function () { if (wasLocked) setTimeout(function () { setLock(true, true); note("已切換並維持鎖定。"); }, 80); });
      } else if (a === "del") {
        if (i === "" || !confirm("刪除視角「" + d.views[+i].name + "」？")) return;
        if (d.def === d.views[+i].name) d.def = null;
        d.views.splice(+i, 1); setPage(d); renderList();
      } else if (a === "def") {
        if (i === "") { if (d.def) { d.def = null; setPage(d); renderList(); note("已取消開頁自動套用。"); } else note("請先選一個視角"); return; }
        d.def = d.def === d.views[+i].name ? null : d.views[+i].name; setPage(d); renderList();
        note(d.def ? "開啟此頁時會自動套用「" + d.def + "」。" : "已取消開頁自動套用。");
      } else if (a === "lock") setLock(!lockedView);
      else if (a === "out") {
        var all = load(), blob = new Blob([JSON.stringify({ format: FORMAT, version: 1, exported_at: new Date().toISOString(), pages: all }, null, 2)], { type: "application/json" });
        var u = URL.createObjectURL(blob), el = document.createElement("a");
        el.href = u; el.download = "視角設定_" + new Date(Date.now() + 8 * 3600e3).toISOString().slice(0, 10).replace(/-/g, "") + ".json";
        document.body.appendChild(el); el.click(); el.remove(); setTimeout(function () { URL.revokeObjectURL(u); }, 2000);
        note("已匯出所有頁面的視角。");
      } else if (a === "in") box.querySelector("[data-f=file]").click();
    });
    box.querySelector("[data-f=file]").onchange = function () {
      var f = this.files && this.files[0]; this.value = "";
      if (!f) return;
      var rd = new FileReader();
      rd.onload = function () {
        try {
          var j = JSON.parse(String(rd.result || "").replace(/^\ufeff/, ""));
          if (j.format !== FORMAT || !j.pages) throw new Error("不是視角設定檔");
          var all = load(), n = 0;
          Object.keys(j.pages).forEach(function (p) {
            var src = j.pages[p] || {}, dst = all[p] || { views: [] };
            dst.views = dst.views || [];
            (src.views || []).forEach(function (v) { if (v && v.name && isFinite(v.lon) && isFinite(v.lat) && v.h > 0) { dst.views = dst.views.filter(function (x) { return x.name !== v.name; }).concat([v]); n++; } });
            if (src.def) dst.def = src.def;
            all[p] = dst;
          });
          save(all); renderList(); note("已匯入 " + n + " 組視角（同名覆蓋）。");
        } catch (e) { note("匯入失敗：" + e.message); }
      };
      rd.readAsText(f, "utf-8");
    };
    box.addEventListener("keydown", function (e) { if (e.key === "Enter" && e.target.dataset.f && e.target.tagName === "INPUT") box.querySelector("[data-a=set]").click(); });
    V.camera.changed.addEventListener(showNums);
    V.camera.percentageChanged = 0.01;
    // 鎖定時，任何程式造成的移動都拉回鎖定的視角
    V.camera.moveEnd.addEventListener(function () {
      if (!lockedView || guard) return;
      if (!same(current(), lockedView)) apply(lockedView);
    });
    V.trackedEntityChanged && V.trackedEntityChanged.addEventListener(function () { if (lockedView && V.trackedEntity) V.trackedEntity = undefined; });
  }

  function attach(v) {
    V = v;
    build();
    var d = pageData();
    // 各頁初始化時會設定自己的視角；稍等再套用記憶的視角／鎖定
    setTimeout(function () {
      if (d.locked) { apply(d.locked, function () { setTimeout(function () { setLock(true, true); note("已還原鎖定的視角。"); }, 80); }); }
      else if (d.def) { var dv = d.views.filter(function (x) { return x.name === d.def; })[0]; if (dv) apply(dv); }
    }, 1200);
  }
  var sceneSeen = null;
  function hookScene() {
    var P = Cesium.Scene && Cesium.Scene.prototype;
    if (!P || P.__vcHook) return;
    P.__vcHook = true;
    var orig = P.render;
    P.render = function () {
      try {
        var c = this.canvas;
        if (c && c.isConnected && c.clientWidth > 300 && (!sceneSeen || c.clientWidth * c.clientHeight > sceneSeen.canvas.clientWidth * sceneSeen.canvas.clientHeight)) sceneSeen = this;
      } catch (e) {}
      return orig.apply(this, arguments);
    };
  }
  function adapter(sc) {
    var w = sc.canvas.closest(".cesium-viewer") || sc.canvas.parentElement;
    return { scene: sc, camera: sc.camera, container: (w && w.parentElement) || document.body };
  }
  function find() {
    var v = window.ATRDC_VIEWER || window.__cesiumViewer;
    if (!v) { try { /* global viewer */ v = typeof viewer !== "undefined" ? viewer : null; } catch (e) { v = null; } }   // eslint-disable-line no-undef
    if (v && v.camera && v.scene && v.container) return v;
    hookScene();
    return sceneSeen ? adapter(sceneSeen) : null;
  }
  // 有些頁面要切到 3D 分頁才載入 Cesium，所以一直等：前 60 秒每 0.5 秒、之後每 2 秒檢查一次
  var tries = 0;
  (function poll() {
    var v = typeof Cesium === "undefined" ? null : find();
    if (v) { attach(v); return; }
    setTimeout(poll, ++tries < 120 ? 500 : 2000);
  })();
  window.ViewCtl = { current: function () { return V ? current() : null; }, apply: function (v) { if (V) apply(v); }, lock: function (on) { if (V) setLock(!!on); } };
})();
