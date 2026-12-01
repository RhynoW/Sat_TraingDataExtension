/* 網路圖磚疊圖（Cesium 版）
 * 圖資目錄：window.MAP_LAYERS（沿用 Rust_WMTS_Server/static/layers.js，由 scripts/sync_web.py 同步）。
 * 圖磚一律走本機代理 /api/tiles/*：補 CORS（Cesium 以 WebGL 貼圖使用圖磚，遠端沒有 CORS 標頭就會被擋）、
 * 磁碟快取（看過的區域離線也能用）。
 * 掛載方式：包裝 Cesium.Scene.prototype.render，每個場景第一次渲染時自動加上「🗺 網路圖磚」面板，
 * 不需修改各頁程式（地球儀、台北覆蓋、海纜…）。 */
(function () {
  "use strict";
  var ML = window.MAP_LAYERS;
  if (!ML) return;

  var TW_RECT = [117.5, 20.5, 123.5, 27.0];          // 台灣圖資之請求範圍（減少無涵蓋處之請求）
  var GLOBAL_IDS = { osm: 1, esri: 1 };
  var OK_TOKENS = /\{(z|x|y|-y|TileMatrix|TileCol|TileRow)\}/g;

  function b64url(s) {
    return btoa(unescape(encodeURIComponent(s))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }
  function usableTemplate(t) {
    return typeof t === "string" && /^https?:\/\//.test(t) && t.replace(OK_TOKENS, "").indexOf("{") < 0;
  }
  function esc(s) {
    return String(s == null ? "" : s).replace(/[&<>"]/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c];
    });
  }

  // 依圖層定義產生代理網址與縮放上限
  function source(def, opt) {
    if (def.kind === "custom") {
      var c = def.svc;
      if (c.kind === "wms") {
        var qs = "&layers=" + encodeURIComponent(c.wms_layers || "") + "&version=" + encodeURIComponent(c.wms_version || "1.1.1") +
          "&format=" + encodeURIComponent(c.format || "image/png");
        return { url: "/api/tiles/wms/{z}/{x}/{y}?t=" + b64url(c.template) + qs, max: c.max_level || 18, min: c.min_level || 0 };
      }
      return { url: "/api/tiles/xyz/{z}/{x}/{y}?t=" + b64url(c.template), max: c.max_level || 18, min: c.min_level || 0 };
    }
    if (def.kind === "nlsc-tile") {
      return {
        url: "/api/tiles/xyz/{z}/{x}/{y}?t=" +
          b64url("https://wmts.nlsc.gov.tw/wmts/" + def.layer + "/default/GoogleMapsCompatible/{z}/{y}/{x}"),
        max: def.maxNativeZoom || 18,
      };
    }
    if (def.wms || def.kind === "wms" || def.kind === "wms-select") {
      var p = {};
      Object.keys(def.wms || {}).forEach(function (k) { p[k.toLowerCase()] = def.wms[k]; });
      if (opt) p.layers = opt;
      var qs = Object.keys(p).map(function (k) { return "&" + encodeURIComponent(k) + "=" + encodeURIComponent(p[k]); }).join("");
      return { url: "/api/tiles/wms/{z}/{x}/{y}?t=" + b64url(def.template) + qs, max: 20 };
    }
    return { url: "/api/tiles/xyz/{z}/{x}/{y}?t=" + b64url(def.template), max: def.maxNativeZoom || def.maxZoom || 19 };
  }

  // ── 目錄整理 ──────────────────────────────────────────────────────────────
  var groupLabel = {};
  (ML.groups || []).forEach(function (g) { groupLabel[g.id] = g.label; });
  var BASES = (ML.layers || []).filter(function (l) {
    return (l.kind === "tile" || l.kind === "wms") && usableTemplate(l.template);
  });
  var OVERLAY_GROUPS = (ML.overlayGroups || []).map(function (g) {
    var items = g.overlays.filter(function (o) {
      if (o.kind === "nlsc-tile") return !!o.layer;
      if (o.kind === "tile-overlay") return usableTemplate(o.template) || (o.wms && /^https?:/.test(o.template));
      if (o.kind === "wms-select") return /^https?:/.test(o.template) && o.options && o.options.length;
      return false;
    });
    return { id: g.id, title: g.title, attribution: g.attribution, items: items };
  }).filter(function (g) { return g.items.length; });
  var OVERLAY_BY_ID = {};
  OVERLAY_GROUPS.forEach(function (g) {
    g.items.forEach(function (o) { OVERLAY_BY_ID[o.id] = { def: o, group: g }; });
  });
  var BASE_BY_ID = {};
  BASES.forEach(function (b) { BASE_BY_ID[b.id] = b; });

  // ── 自訂圖磚服務（管理者在面板登錄，存 user_private\custom_tiles.json；所有使用者可選用）──────────
  var CUSTOM_READY = false, IS_ADMIN = false, CUSTOM = [];
  groupLabel.__custom = "自訂服務";
  function addCustom(list) {
    CUSTOM = list || [];
    if (!CUSTOM.length) return;
    var items = CUSTOM.map(function (c) {
      return { id: "cust:" + c.id, kind: "custom", svc: c, label: c.name, panelLabel: c.name, group: "__custom",
        hint: (c.tiling === "geographic" ? "EPSG:4326" : "") + (c.allow_private ? " 內網" : "") };
    });
    items.forEach(function (d) { BASES.push(d); BASE_BY_ID[d.id] = d; });
    var g = { id: "__custom", title: "🔗 自訂圖磚服務", attribution: "", items: items };
    OVERLAY_GROUPS.unshift(g);
    items.forEach(function (o) { OVERLAY_BY_ID[o.id] = { def: o, group: g }; });
  }
  Promise.all([
    fetch("/api/tiles/custom").then(function (r) { return r.ok ? r.json() : { services: [] }; }).catch(function () { return { services: [] }; }),
    fetch("/api/auth/me").then(function (r) { return r.ok ? r.json() : {}; }).catch(function () { return {}; }),
  ]).then(function (a) {
    addCustom(a[0].services);
    IS_ADMIN = (a[1].perms || []).indexOf("admin") >= 0;
  }).then(function () { CUSTOM_READY = true; });

  // 離線準備頁用：全部圖層的代理網址樣板、格網與範圍（含自訂服務）
  window.NetTilesCatalog = function () {
    function item(d, kind) {
      var opt = d.kind === "wms-select" && d.options && d.options[0] ? d.options[0].id : null;
      var s = source(d, opt);
      var geo = d.kind === "custom" && d.svc.tiling === "geographic";
      var r = d.kind === "custom" ? (d.svc.bbox || null) : (GLOBAL_IDS[d.id] ? null : TW_RECT.slice());
      return { id: d.id, kind: kind, label: d.label || d.panelLabel || d.id, group: d.kind === "custom" ? "自訂服務" : (groupLabel[d.group] || d.group || ""),
        url: s.url, max: s.max, tiling: geo ? "geographic" : "mercator", rect: r };
    }
    var out = [];
    BASES.forEach(function (b) { out.push(item(b, "底圖")); });
    OVERLAY_GROUPS.forEach(function (g) {
      g.items.forEach(function (o) { if (o.kind !== "custom") { var it = item(o, "疊圖"); it.group = g.title; out.push(it); } });
    });
    return out;
  };
  window.NetTilesReady = new Promise(function (res) {
    var t = setInterval(function () { if (CUSTOM_READY) { clearInterval(t); res(window.NetTilesCatalog()); } }, 50);
  });

  // WMTS GetCapabilities 解析（只取能在 3D 地球儀使用的 TileMatrixSet：Web Mercator 或經緯度 2×1 格網）
  var SCALE0 = { mercator: 559082264.0287178, geographic: 279541132.0143589 };   // 第 0 層比例尺分母（0.28 mm 像素）
  function kids(el, name) {
    return Array.prototype.filter.call(el ? el.children : [], function (c) { return c.localName === name; });
  }
  function kid(el, name) { return kids(el, name)[0] || null; }
  function txt(el, name) { var k = kid(el, name); return k ? k.textContent.trim() : ""; }
  function parseTms(t) {
    var crs = txt(t, "SupportedCRS");
    var mats = kids(t, "TileMatrix").map(function (m) {
      return { id: txt(m, "Identifier"), scale: parseFloat(txt(m, "ScaleDenominator")), w: +txt(m, "MatrixWidth"), h: +txt(m, "MatrixHeight") };
    });
    var res = { id: txt(t, "Identifier"), crs: crs, ok: false, why: "" };
    if (!mats.length) { res.why = "沒有 TileMatrix"; return res; }
    var tiling = /3857|900913|102100|GoogleMapsCompatible/i.test(crs + res.id) ? "mercator" : (/4326|CRS84/i.test(crs) ? "geographic" : "");
    if (!tiling) { res.why = "座標系統 " + crs + " 不是 Web Mercator 或經緯度，3D 地球儀無法使用"; return res; }
    var prefix = null, levels = [];
    for (var i = 0; i < mats.length; i++) {
      var m = mats[i], L = Math.log2(SCALE0[tiling] / m.scale), Lr = Math.round(L);
      if (!isFinite(L) || Math.abs(L - Lr) > 0.02 || Lr < 0) { res.why = "第 " + m.id + " 層比例尺不是標準格網"; return res; }
      var mm = /^(.*?)(\d+)$/.exec(m.id);
      if (!mm || +mm[2] !== Lr) { res.why = "層級代號「" + m.id + "」與標準層級 " + Lr + " 不一致"; return res; }
      if (prefix == null) prefix = mm[1]; else if (prefix !== mm[1]) { res.why = "層級代號前綴不一致"; return res; }
      levels.push(Lr);
    }
    res.ok = true; res.tiling = tiling; res.prefix = prefix;
    res.min = Math.min.apply(null, levels); res.max = Math.max.apply(null, levels);
    return res;
  }
  function parseCaps(xml, capsUrl) {
    var doc = new DOMParser().parseFromString(xml, "application/xml");
    if (doc.getElementsByTagName("parsererror").length) throw new Error("不是有效的 XML");
    var root = doc.documentElement;
    if (root.localName !== "Capabilities") throw new Error("不是 WMTS GetCapabilities（根元素為 " + root.localName + "）");
    var contents = kid(root, "Contents");
    var tms = {};
    kids(contents, "TileMatrixSet").forEach(function (t) { var r = parseTms(t); tms[r.id] = r; });
    var kvp = "";
    Array.prototype.forEach.call(root.getElementsByTagNameNS("*", "Operation"), function (op) {
      if (op.getAttribute("name") !== "GetTile") return;
      Array.prototype.forEach.call(op.getElementsByTagNameNS("*", "Get"), function (g) {
        var href = g.getAttributeNS("http://www.w3.org/1999/xlink", "href") || g.getAttribute("xlink:href") || "";
        var kv = Array.prototype.some.call(g.getElementsByTagNameNS("*", "Value"), function (v) { return /KVP/i.test(v.textContent); });
        if (href && (kv || !kvp)) kvp = href;
      });
    });
    var layers = kids(contents, "Layer").map(function (l) {
      var style = "";
      kids(l, "Style").forEach(function (st) { if (!style || st.getAttribute("isDefault") === "true") style = txt(st, "Identifier"); });
      var dims = {};
      kids(l, "Dimension").forEach(function (d) { dims[txt(d, "Identifier")] = txt(d, "Default") || txt(d, "Value"); });
      var res = kids(l, "ResourceURL").filter(function (r) { return (r.getAttribute("resourceType") || "tile") === "tile"; })
        .map(function (r) { return { format: r.getAttribute("format") || "", template: r.getAttribute("template") || "" }; });
      var bb = kid(l, "WGS84BoundingBox"), bbox = null;
      if (bb) {
        var lo = txt(bb, "LowerCorner").split(/\s+/).map(Number), up = txt(bb, "UpperCorner").split(/\s+/).map(Number);
        if (lo.length === 2 && up.length === 2 && lo.concat(up).every(isFinite)) bbox = [lo[0], lo[1], up[0], up[1]];
      }
      return { id: txt(l, "Identifier"), title: txt(l, "Title") || txt(l, "Identifier"), style: style, dims: dims, res: res, bbox: bbox,
        formats: kids(l, "Format").map(function (f) { return f.textContent.trim(); }),
        tms: kids(l, "TileMatrixSetLink").map(function (k) { return txt(k, "TileMatrixSet"); }) };
    });
    return { layers: layers, tms: tms, kvp: kvp, capsUrl: capsUrl };
  }
  // 圖層＋TileMatrixSet → 代理用樣板
  function capsTemplate(caps, layer, tmsId) {
    var t = caps.tms[tmsId];
    if (!t || !t.ok) throw new Error(t ? t.why : "找不到 TileMatrixSet " + tmsId);
    var tm = t.prefix + "{z}", tpl, fmt = "";
    var r = layer.res.filter(function (x) { return /png|jpe?g/i.test(x.format); })[0] || layer.res[0];
    if (r && r.template) {
      fmt = r.format;
      tpl = r.template.replace(/\{Style\}/gi, layer.style || "default").replace(/\{TileMatrixSet\}/gi, tmsId)
        .replace(/\{TileMatrix\}/gi, tm).replace(/\{TileRow\}/gi, "{y}").replace(/\{TileCol\}/gi, "{x}");
      Object.keys(layer.dims).forEach(function (k) { tpl = tpl.split("{" + k + "}").join(layer.dims[k]); });
    } else {
      if (!caps.kvp) throw new Error("服務沒有提供 ResourceURL 或 KVP 的 GetTile 網址");
      fmt = layer.formats.filter(function (f) { return /png|jpe?g/i.test(f); })[0] || layer.formats[0] || "image/png";
      var base = caps.kvp.replace(/[?&]+$/, "");
      tpl = base + (base.indexOf("?") >= 0 ? "&" : "?") + "SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=" + encodeURIComponent(layer.id) +
        "&STYLE=" + encodeURIComponent(layer.style || "default") + "&TILEMATRIXSET=" + encodeURIComponent(tmsId) +
        "&TILEMATRIX=" + encodeURIComponent(t.prefix).replace(/%7B/g, "{").replace(/%7D/g, "}") + "{z}&TILEROW={y}&TILECOL={x}&FORMAT=" + encodeURIComponent(fmt);
    }
    if (/\{(?!z\}|x\}|y\})[^}]*\}/.test(tpl)) throw new Error("樣板仍有無法代入的代號：" + tpl.match(/\{(?!z\}|x\}|y\})[^}]*\}/)[0]);
    return { template: tpl, tiling: t.tiling, min: t.min, max: Math.min(t.max, 24), format: fmt };
  }

  function customAdminHtml() {
    return '<details class="nt-cform"><summary>⚙ 管理自訂圖磚服務（管理者）</summary>' +
      '<div class="nt-note">輸入 WMTS GetCapabilities 網址按「解析」選圖層，或直接填 XYZ／WMTS RESTful 樣板（{z}/{x}/{y} 或 {TileMatrix}/{TileCol}/{TileRow}）。' +
      '圖磚經本機代理與快取；內網服務請勾選「允許內網位址」（127.x、169.254.x 一律不可）。</div>' +
      '<input type="text" class="nt-c-name" placeholder="名稱（例：單位內部底圖）" maxlength="64">' +
      '<input type="text" class="nt-c-caps" placeholder="GetCapabilities 網址（選填）">' +
      '<label><input type="checkbox" class="nt-c-priv"><span>允許內網位址（10.x、172.16–31.x、192.168.x 等）</span></label>' +
      '<button type="button" class="nt-c-parse">解析</button>' +
      '<select class="nt-c-layer" style="display:none;margin-top:4px"></select>' +
      '<select class="nt-c-tms" style="display:none;margin-top:4px"></select>' +
      '<input type="text" class="nt-c-tpl" placeholder="樣板網址">' +
      '<div class="nt-row">格網<select class="nt-c-tiling" style="flex:1"><option value="mercator">Web Mercator（EPSG:3857）</option><option value="geographic">經緯度（EPSG:4326）</option></select></div>' +
      '<div class="nt-row">層級<input type="number" class="nt-c-min" min="0" max="24" value="0" style="width:60px">～<input type="number" class="nt-c-max" min="0" max="24" value="18" style="width:60px"></div>' +
      '<input type="text" class="nt-c-bbox" placeholder="範圍（選填）：西,南,東,北，例 119,21.5,122.5,25.5">' +
      '<button type="button" class="nt-c-save pri">儲存</button>' +
      '<div class="nt-cmsg"></div>' +
      '<div class="nt-clist">' + CUSTOM.map(function (c) {
        return '<div><span title="' + esc(c.template) + '">' + esc(c.name) + '</span><button type="button" data-cdel="' + esc(c.id) + '">刪除</button></div>';
      }).join("") + '</div></details>';
  }
  function customAdminBind(panel) {
    var q = function (c) { return panel.querySelector(c); };
    var msgEl = q(".nt-cmsg"), caps = null;
    function msg(t, ok) { msgEl.textContent = t; msgEl.className = "nt-cmsg " + (ok ? "ok" : "bad"); }
    function api(method, url, body) {
      var o = { method: method, headers: {} };
      if (body) { o.body = JSON.stringify(body); o.headers["Content-Type"] = "application/json"; }
      return fetch(url, o).then(function (r) {
        var ct = r.headers.get("content-type") || "";
        return (ct.indexOf("json") >= 0 ? r.json() : r.text()).then(function (d) {
          if (!r.ok) throw new Error((d && d.error) || ("HTTP " + r.status));
          return d;
        });
      });
    }
    function fill() {
      var layer = caps.layers[+q(".nt-c-layer").value];
      var opts = layer.tms.map(function (id) {
        var t = caps.tms[id];
        return '<option value="' + esc(id) + '"' + (t && t.ok ? "" : " disabled") + ">" + esc(id) + (t && t.ok ? "" : "（不支援：" + esc(t ? t.why : "未定義") + "）") + "</option>";
      });
      q(".nt-c-tms").innerHTML = opts.join("");
      var first = layer.tms.filter(function (id) { return caps.tms[id] && caps.tms[id].ok; })[0];
      if (first) q(".nt-c-tms").value = first;
      apply();
    }
    function apply() {
      var layer = caps.layers[+q(".nt-c-layer").value];
      try {
        var r = capsTemplate(caps, layer, q(".nt-c-tms").value);
        q(".nt-c-tpl").value = r.template; q(".nt-c-tiling").value = r.tiling;
        q(".nt-c-min").value = r.min; q(".nt-c-max").value = r.max;
        if (layer.bbox) q(".nt-c-bbox").value = layer.bbox.map(function (x) { return +x.toFixed(4); }).join(",");
        if (!q(".nt-c-name").value) q(".nt-c-name").value = layer.title;
        msg("已帶入圖層「" + layer.title + "」（" + r.format + "，第 " + r.min + "–" + r.max + " 層）", true);
      } catch (e) { msg(e.message); }
    }
    q(".nt-c-parse").onclick = function () {
      var u = q(".nt-c-caps").value.trim();
      if (!u) { msg("請先輸入 GetCapabilities 網址"); return; }
      msg("讀取中…", true);
      api("GET", "/api/tiles/custom/caps?url=" + encodeURIComponent(u) + (q(".nt-c-priv").checked ? "&allow_private=1" : "")).then(function (xml) {
        caps = parseCaps(xml, u);
        if (!caps.layers.length) throw new Error("沒有任何圖層");
        q(".nt-c-layer").innerHTML = caps.layers.map(function (l, i) { return '<option value="' + i + '">' + esc(l.title) + (l.title !== l.id ? "（" + esc(l.id) + "）" : "") + "</option>"; }).join("");
        q(".nt-c-layer").style.display = q(".nt-c-tms").style.display = "block";
        fill();
      }).catch(function (e) { msg(e.message); });
    };
    q(".nt-c-layer").onchange = fill;
    q(".nt-c-tms").onchange = apply;
    q(".nt-c-save").onclick = function () {
      var bb = q(".nt-c-bbox").value.trim(), bbox = null;
      if (bb) {
        bbox = bb.split(/[,，\s]+/).map(Number);
        if (bbox.length !== 4 || !bbox.every(isFinite)) { msg("範圍格式：西,南,東,北（度）"); return; }
      }
      var body = { name: q(".nt-c-name").value.trim(), kind: "xyz", template: q(".nt-c-tpl").value.trim(), tiling: q(".nt-c-tiling").value,
        min_level: +q(".nt-c-min").value || 0, max_level: +q(".nt-c-max").value || 18, bbox: bbox,
        allow_private: q(".nt-c-priv").checked, caps_url: q(".nt-c-caps").value.trim() };
      api("POST", "/api/tiles/custom", body).then(function () {
        msg("已儲存，重新整理頁面後生效…", true);
        setTimeout(function () { location.reload(); }, 800);
      }).catch(function (e) { msg(e.message); });
    };
    Array.prototype.forEach.call(panel.querySelectorAll("button[data-cdel]"), function (b) {
      b.onclick = function () {
        var c = CUSTOM.filter(function (x) { return x.id === b.dataset.cdel; })[0];
        if (!c || !confirm("刪除自訂圖磚服務「" + c.name + "」？")) return;
        api("DELETE", "/api/tiles/custom/" + encodeURIComponent(c.id)).then(function () { location.reload(); }).catch(function (e) { msg(e.message); });
      };
    });
  }

  // ── 樣式 ──────────────────────────────────────────────────────────────────
  function injectCss() {
    if (document.getElementById("nt-css")) return;
    var css = document.createElement("style");
    css.id = "nt-css";
    css.textContent = [
      ".nt-btn{position:absolute;left:10px;top:10px;z-index:20;background:rgba(22,27,34,.92);color:#e6edf3;",
      "border:1px solid #30363d;border-radius:18px;padding:6px 12px;font:13px 'Microsoft JhengHei','Noto Sans TC',sans-serif;cursor:pointer}",
      ".nt-btn:hover,.nt-btn.on{border-color:#58a6ff;color:#79c0ff}",
      ".nt-panel{position:absolute;left:10px;top:48px;z-index:20;width:320px;max-width:calc(100% - 20px);max-height:calc(100% - 140px);",
      "overflow:auto;background:rgba(13,17,23,.95);color:#c9d1d9;border:1px solid #30363d;border-radius:10px;",
      "padding:10px 12px;font:12px 'Microsoft JhengHei','Noto Sans TC',sans-serif;display:none;box-shadow:0 6px 24px rgba(0,0,0,.5)}",
      ".nt-panel.open{display:block}",
      ".nt-panel h4{margin:6px 0 6px;font-size:13px;color:#e6edf3}",
      ".nt-panel select{width:100%;background:#0d1117;color:#e6edf3;border:1px solid #30363d;border-radius:6px;padding:4px}",
      ".nt-row{display:flex;align-items:center;gap:6px;margin:4px 0}",
      ".nt-row input[type=range]{flex:1}",
      ".nt-panel details{border-top:1px solid #21262d;padding:4px 0}",
      ".nt-panel summary{cursor:pointer;color:#e6edf3;padding:2px 0}",
      ".nt-panel label{display:flex;gap:6px;align-items:flex-start;margin:3px 0 3px 4px;cursor:pointer}",
      ".nt-hint{color:#8b949e}",
      ".nt-op{width:64px}",
      ".nt-attr{margin-top:8px;color:#8b949e;font-size:11px;line-height:1.5}",
      ".nt-attr a{color:#58a6ff}",
      ".nt-note{color:#8b949e;font-size:11px;margin:2px 0 6px}",
      ".nt-cform input[type=text],.nt-cform input[type=number]{width:100%;box-sizing:border-box;background:#0d1117;color:#e6edf3;border:1px solid #30363d;border-radius:6px;padding:4px;margin:2px 0}",
      ".nt-cform button{background:#21262d;color:#e6edf3;border:1px solid #30363d;border-radius:6px;padding:3px 10px;cursor:pointer;margin:4px 4px 0 0}",
      ".nt-cform button.pri{border-color:#238636;background:#238636}",
      ".nt-cmsg{font-size:11px;margin-top:4px;white-space:pre-wrap}",
      ".nt-cmsg.bad{color:#f85149}.nt-cmsg.ok{color:#3fb950}",
      ".nt-clist div{display:flex;gap:6px;align-items:center;margin:2px 0}.nt-clist span{flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}",
    ].join("");
    document.head.appendChild(css);
  }

  // ── 每個 Cesium 場景一份控制器 ─────────────────────────────────────────────
  function attach(scene) {
    var container = scene.canvas.closest(".cesium-viewer") || scene.canvas.parentElement;
    if (!container || scene.canvas.clientWidth < 320) return false;   // 容器尚未顯示：下次渲染再試
    injectCss();
    var layers = scene.imageryLayers;
    var storeKey = "netTiles:" + location.pathname;
    var state = { base: "", baseAlpha: 1, overlays: {}, hima: null };   // overlays: id → {alpha, opt}；hima: {band, back, alpha}
    try { Object.assign(state, JSON.parse(localStorage.getItem(storeKey) || "{}")); } catch (e) { /* 無痕或停用儲存 */ }
    var live = { base: null, overlays: {}, hima: null };     // 實際 ImageryLayer
    var himaInfo = {};                                        // layer → {latest, template, max_level}
    var busy = false;

    function save() {
      try { localStorage.setItem(storeKey, JSON.stringify(state)); } catch (e) { /* 忽略 */ }
    }
    function rect(def) {
      if (def.kind === "custom") {
        var b = def.svc.bbox;
        return b ? Cesium.Rectangle.fromDegrees(b[0], b[1], b[2], b[3]) : undefined;
      }
      return GLOBAL_IDS[def.id] ? undefined : Cesium.Rectangle.fromDegrees(TW_RECT[0], TW_RECT[1], TW_RECT[2], TW_RECT[3]);
    }
    function makeLayer(def, opt, alpha) {
      var s = source(def, opt);
      var geo = def.kind === "custom" && def.svc.tiling === "geographic";
      var provider = new Cesium.UrlTemplateImageryProvider({
        url: s.url, maximumLevel: s.max, minimumLevel: s.min || 0, rectangle: rect(def),
        tilingScheme: geo ? new Cesium.GeographicTilingScheme() : new Cesium.WebMercatorTilingScheme(),
      });
      var l = new Cesium.ImageryLayer(provider, { alpha: alpha });
      l.__nt = true;
      return l;
    }
    function alive(l) { return l && !l.isDestroyed() && layers.contains(l); }

    // Himawari：最新時刻往前 back×10 分鐘之 ISO 時刻
    function himaTime() {
      var info = state.hima && himaInfo[state.hima.band];
      if (!info || !info.latest) return null;
      var t = new Date(Date.parse(info.latest) - (state.hima.back || 0) * 600000);
      return t.toISOString().replace(/\.\d{3}Z$/, "Z");
    }
    function makeHimaLayer(band, time, alpha) {
      var info = himaInfo[band];
      var provider = new Cesium.UrlTemplateImageryProvider({
        url: "/api/tiles/xyz/{z}/{x}/{y}?t=" + b64url(info.template.replace("{time}", time)),
        maximumLevel: info.max_level, tilingScheme: new Cesium.WebMercatorTilingScheme(),
      });
      var l = new Cesium.ImageryLayer(provider, { alpha: alpha });
      l.__nt = true; l.__key = band + "@" + time;
      return l;
    }

    // 讓本模組圖層維持在正確位置：底圖在原底圖之上、疊圖在最上層；被頁面 removeAll 銷毀時自動重建
    function reconcile() {
      if (busy) return;
      busy = true;
      try {
        if (alive(live.base) && live.base.__id !== state.base) { layers.remove(live.base, true); live.base = null; }
        if (state.base && BASE_BY_ID[state.base]) {
          if (!alive(live.base)) {
            live.base = makeLayer(BASE_BY_ID[state.base], null, state.baseAlpha);
            live.base.__id = state.base;
            layers.add(live.base);
          }
          live.base.alpha = state.baseAlpha;
          layers.lowerToBottom(live.base);
          if (layers.length > 1) layers.raise(live.base);
        } else if (alive(live.base)) {
          layers.remove(live.base, true); live.base = null;
        }
        // Himawari 全圓盤：疊在底圖之上、台灣疊圖之下
        var ht = himaTime();
        var hkey = ht ? state.hima.band + "@" + ht : "";
        if (alive(live.hima) && live.hima.__key !== hkey) { layers.remove(live.hima, true); live.hima = null; }
        if (hkey) {
          if (!alive(live.hima)) { live.hima = makeHimaLayer(state.hima.band, ht, state.hima.alpha); layers.add(live.hima); }
          live.hima.alpha = state.hima.alpha;
          layers.raiseToTop(live.hima);
        }
        Object.keys(live.overlays).forEach(function (id) {
          var o = live.overlays[id];
          var want = state.overlays[id];
          if (!want || (want.opt || "") !== (o.__opt || "")) { if (alive(o)) layers.remove(o, true); delete live.overlays[id]; }
        });
        Object.keys(state.overlays).forEach(function (id) {
          var info = OVERLAY_BY_ID[id];
          if (!info) return;
          var want = state.overlays[id];
          var l = live.overlays[id];
          if (!alive(l)) {
            l = makeLayer(info.def, want.opt, want.alpha);
            l.__opt = want.opt || "";
            layers.add(l);
            live.overlays[id] = l;
          }
          l.alpha = want.alpha;
          layers.raiseToTop(l);
        });
      } finally {
        busy = false;
      }
      renderAttr();
      scene.requestRender();
    }
    layers.layerAdded.addEventListener(function (l) { if (!l.__nt) setTimeout(reconcile, 0); });
    layers.layerRemoved.addEventListener(function (l) { if (!busy) setTimeout(reconcile, 0); });

    // ── UI ──
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "nt-btn";
    btn.textContent = "🗺 網路圖磚";
    btn.title = "疊加台灣公開 WMTS／WMS 圖資（國土測繪中心、中研院、地調中心…）";
    var panel = document.createElement("div");
    panel.className = "nt-panel";
    btn.onclick = function () { panel.classList.toggle("open"); btn.classList.toggle("on"); };

    var html = ['<h4>底圖</h4><select class="nt-base"><option value="">（頁面原底圖）</option>'];
    var byGroup = {};
    BASES.forEach(function (b) { (byGroup[b.group || ""] = byGroup[b.group || ""] || []).push(b); });
    Object.keys(byGroup).forEach(function (g) {
      html.push('<optgroup label="' + esc(g ? (groupLabel[g] || g) : "一般底圖") + '">');
      byGroup[g].forEach(function (b) { html.push('<option value="' + esc(b.id) + '">' + esc(b.label) + "</option>"); });
      html.push("</optgroup>");
    });
    html.push('</select><div class="nt-row">透明度<input type="range" class="nt-base-alpha" min="0" max="1" step="0.05"></div>');
    html.push('<h4>☁ Himawari 氣象衛星全圓盤</h4>' +
      '<label><input type="checkbox" class="nt-hima-on"><span style="flex:1">顯示（每 10 分鐘，NASA GIBS 重投影）</span></label>' +
      '<select class="nt-hima-band">' +
      '<option value="Himawari_AHI_Band13_Clean_Infrared">紅外 Band 13（10.4 µm，晝夜皆可）</option>' +
      '<option value="Himawari_AHI_Band3_Red_Visible_1km">可見光 Band 3（0.64 µm，1 km，僅白天）</option>' +
      '<option value="Himawari_AHI_Air_Mass">氣團 RGB（Air Mass）</option></select>' +
      '<div class="nt-row">時間<input type="range" class="nt-hima-back" min="0" max="144" step="1" style="direction:rtl"></div>' +
      '<div class="nt-row"><span class="nt-hima-time nt-hint" style="flex:1">—</span>' +
      '<button type="button" class="nt-hima-play" style="background:#21262d;color:#e6edf3;border:1px solid #30363d;border-radius:6px;padding:2px 8px;cursor:pointer">▶ 近 2 小時動畫</button></div>' +
      '<div class="nt-row">透明度<input type="range" class="nt-hima-alpha" min="0" max="1" step="0.05"></div>' +
      '<div class="nt-note">地球儀疊圖為 NASA GIBS 重投影，約落後 1 小時；最新影像見下方 JMA 全圓盤。</div>' +
      '<h4>🛰 JMA 最新全圓盤影像（約落後 10~20 分鐘）</h4>' +
      '<select class="nt-jma-band"></select>' +
      '<div class="nt-row"><span class="nt-jma-time nt-hint" style="flex:1">—</span>' +
      '<a class="nt-jma-dl" href="#" style="color:#58a6ff;text-decoration:none;white-space:nowrap">⬇ 下載</a></div>' +
      '<a class="nt-jma-open" href="#" target="_blank" rel="noopener" title="另開分頁看原尺寸">' +
      '<img class="nt-jma-img" alt="Himawari-9 全圓盤" style="display:none;width:100%;border-radius:6px;margin-top:4px;background:#fff"></a>' +
      '<div class="nt-note">來源：<a href="https://www.data.jma.go.jp/mscweb/data/himawari/list_fd_.html" target="_blank" rel="noopener" style="color:#58a6ff">JMA 氣象衛星中心</a>' +
      '（601×601 地球同步視角，已含海岸線與經緯網；不疊到地球儀上）。檔名時刻為觀測起始，影像上的標註時刻約晚 10 分鐘。</div>');
    html.push('<h4>疊圖</h4><div class="nt-note">台灣公開圖資，請放大至台灣區域查看；首次載入需連網，之後自動快取。</div>');
    OVERLAY_GROUPS.forEach(function (g) {
      var open = g.items.some(function (o) { return state.overlays[o.id]; });
      html.push("<details" + (open || g.id === "__custom" ? " open" : "") + "><summary>" + esc(g.title) + " <span class=\"nt-hint\">(" + g.items.length + ")</span></summary>");
      g.items.forEach(function (o) {
        html.push('<label><input type="checkbox" data-ov="' + esc(o.id) + '"><span style="flex:1">' + esc(o.panelLabel || o.label) +
          (o.hint ? ' <span class="nt-hint">' + esc(o.hint) + "</span>" : "") + "</span>" +
          '<input type="range" class="nt-op" data-op="' + esc(o.id) + '" min="0" max="1" step="0.05" title="透明度"></label>');
        if (o.kind === "wms-select") {
          html.push('<select data-opt="' + esc(o.id) + '" style="margin:0 0 4px 24px;width:calc(100% - 24px)">' +
            o.options.map(function (x) { return '<option value="' + esc(x.id) + '">' + esc(x.label) + "</option>"; }).join("") + "</select>");
        }
      });
      html.push("</details>");
    });
    if (IS_ADMIN) html.push(customAdminHtml());
    html.push('<div class="nt-attr"></div>');
    panel.innerHTML = html.join("");
    if (IS_ADMIN) customAdminBind(panel);
    container.appendChild(btn);
    container.appendChild(panel);

    var baseSel = panel.querySelector(".nt-base");
    var baseAlpha = panel.querySelector(".nt-base-alpha");
    baseSel.value = BASE_BY_ID[state.base] ? state.base : "";
    baseAlpha.value = state.baseAlpha;
    baseSel.onchange = function () { state.base = baseSel.value; save(); reconcile(); };
    baseAlpha.oninput = function () { state.baseAlpha = +baseAlpha.value; save(); reconcile(); };

    panel.querySelectorAll("input[data-ov]").forEach(function (cb) {
      var id = cb.dataset.ov;
      var def = OVERLAY_BY_ID[id].def;
      var op = panel.querySelector('input[data-op="' + id + '"]');
      var sel = panel.querySelector('select[data-opt="' + id + '"]');
      var cur = state.overlays[id];
      cb.checked = !!cur;
      op.value = cur ? cur.alpha : (def.opacity != null ? def.opacity : 1);
      if (sel && cur && cur.opt) sel.value = cur.opt;
      function apply() {
        if (cb.checked) state.overlays[id] = { alpha: +op.value, opt: sel ? sel.value : "" };
        else delete state.overlays[id];
        save(); reconcile();
      }
      cb.onchange = apply;
      op.oninput = function () { if (cb.checked) apply(); };
      if (sel) sel.onchange = function () { if (cb.checked) apply(); };
    });

    var hOn = panel.querySelector(".nt-hima-on");
    var hBand = panel.querySelector(".nt-hima-band");
    var hBack = panel.querySelector(".nt-hima-back");
    var hAlpha = panel.querySelector(".nt-hima-alpha");
    var hTime = panel.querySelector(".nt-hima-time");
    var hPlay = panel.querySelector(".nt-hima-play");
    var hs = state.hima || { band: "Himawari_AHI_Band13_Clean_Infrared", back: 0, alpha: 0.75 };
    hOn.checked = !!state.hima;
    hBand.value = hs.band; hBack.value = hs.back || 0; hAlpha.value = hs.alpha;
    function himaApply() {
      state.hima = hOn.checked ? { band: hBand.value, back: +hBack.value, alpha: +hAlpha.value } : null;
      save(); reconcile(); himaLabel();
    }
    function himaLabel() {
      var t = himaTime() || (function () {
        var info = himaInfo[hBand.value];
        return info && info.latest ? new Date(Date.parse(info.latest) - hBack.value * 600000).toISOString() : null;
      })();
      if (!t) { hTime.textContent = "最新時刻查詢中…（需連網）"; return; }
      var d = new Date(t);
      var tw = new Date(d.getTime() + 8 * 3600000).toISOString().slice(5, 16).replace("T", " ");
      hTime.textContent = d.toISOString().slice(5, 16).replace("T", " ") + " UTC（台灣 " + tw + "）" + (+hBack.value ? "" : "・最新");
    }
    hOn.onchange = himaApply; hBand.onchange = himaApply; hAlpha.oninput = himaApply;
    hBack.oninput = function () { himaLabel(); };
    hBack.onchange = himaApply;
    var playTimer = null;
    hPlay.onclick = function () {
      if (playTimer) { clearInterval(playTimer); playTimer = null; hPlay.textContent = "▶ 近 2 小時動畫"; return; }
      hOn.checked = true;
      var k = 12;
      hPlay.textContent = "■ 停止";
      playTimer = setInterval(function () {
        hBack.value = k; himaApply();
        k = k > 0 ? k - 1 : 12;
      }, 1500);
    };
    // JMA 最新全圓盤：面板展開時查詢最新一格，每 5 分鐘更新
    var jBand = panel.querySelector(".nt-jma-band"), jTime = panel.querySelector(".nt-jma-time");
    var jImg = panel.querySelector(".nt-jma-img"), jDl = panel.querySelector(".nt-jma-dl"), jOpen = panel.querySelector(".nt-jma-open");
    var jmaTimer = null;
    function jmaLoad() {
      jTime.textContent = "查詢最新影像中…（需連網）";
      fetch("/api/himawari/jma_latest?band=" + encodeURIComponent(jBand.value || "b13")).then(function (r) { return r.json(); }).then(function (d) {
        if (!jBand.options.length) {
          jBand.innerHTML = d.bands.map(function (b) { return '<option value="' + esc(b.id) + '">' + esc(b.label) + "</option>"; }).join("");
          jBand.value = d.band;
        }
        var L = d.latest;
        if (!L) { jTime.textContent = "JMA 目前沒有今天的影像（或離線）"; jImg.style.display = "none"; return; }
        var t = new Date(L.slot), tw = new Date(t.getTime() + 8 * 3600000).toISOString();
        var day = L.slot.slice(0, 10).replace(/-/g, "");
        var src = "/api/himawari/jma_img?band=" + d.band + "&hhmm=" + L.hhmm + "&date=" + day;
        jTime.textContent = L.slot.slice(5, 16).replace("T", " ") + " UTC（台灣 " + tw.slice(5, 16).replace("T", " ") + "）・" + L.age_min + " 分鐘前";
        jImg.src = src; jImg.style.display = "block";
        jOpen.href = src; jDl.href = src + "&dl=1";
      }).catch(function () { jTime.textContent = "無法連線 JMA（離線？）"; });
    }
    jBand.onchange = jmaLoad;
    btn.addEventListener("click", function () {
      if (!panel.classList.contains("open")) { clearInterval(jmaTimer); jmaTimer = null; return; }
      jmaLoad();
      if (!jmaTimer) jmaTimer = setInterval(jmaLoad, 300000);
    });

    fetch("/api/himawari/latest").then(function (r) { return r.json(); }).then(function (d) {
      (d.layers || []).forEach(function (l) { himaInfo[l.layer] = l; });
      himaLabel(); reconcile();
    }).catch(function () { hTime.textContent = "無法取得 Himawari 最新時刻（離線？）"; });

    function renderAttr() {
      var parts = [];
      if (state.base && BASE_BY_ID[state.base] && BASE_BY_ID[state.base].attribution) parts.push(BASE_BY_ID[state.base].attribution);
      if (state.hima) parts.push('Himawari-9 AHI（JMA）經 <a href="https://www.earthdata.nasa.gov/gibs" target="_blank" rel="noopener">NASA GIBS</a>');
      Object.keys(state.overlays).forEach(function (id) {
        var g = OVERLAY_BY_ID[id] && OVERLAY_BY_ID[id].group;
        if (g && g.attribution && parts.indexOf(g.attribution) < 0) parts.push(g.attribution);
      });
      var box = panel.querySelector(".nt-attr");
      // 出處字串來自圖資目錄（含連結 HTML），非使用者輸入
      box.innerHTML = parts.length ? "出處：" + parts.join("；") : "圖資目錄：Rust_WMTS_Server layers.js";
      var n = (state.base ? 1 : 0) + (state.hima ? 1 : 0) + Object.keys(state.overlays).length;
      btn.textContent = "🗺 網路圖磚" + (n ? "（" + n + "）" : "");
    }
    reconcile();
    return true;
  }

  // ── 掛載：等 Cesium 載入後包裝 Scene.render ─────────────────────────────────
  function hook() {
    if (!window.Cesium || !Cesium.Scene || !Cesium.Scene.prototype) return false;
    var proto = Cesium.Scene.prototype;
    if (proto.__ntHooked) return true;
    var orig = proto.render;
    proto.render = function () {
      if (!this.__ntDone && CUSTOM_READY) {
        try { this.__ntDone = attach(this) !== false; } catch (e) { this.__ntDone = true; console.warn("網路圖磚面板初始化失敗", e); }
      }
      return orig.apply(this, arguments);
    };
    proto.__ntHooked = true;
    return true;
  }
  if (!hook()) {
    var tries = 0;
    var timer = setInterval(function () { if (hook() || ++tries > 600) clearInterval(timer); }, 100);   // 沒有 Cesium 的頁面（離線準備）60 秒後停止
  }
})();
