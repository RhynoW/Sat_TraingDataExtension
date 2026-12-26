/* 離線準備頁（src/offline.rs）：依序呼叫資料庫更新、星歷重抓、雲量與圖磚預先下載，並顯示 data 內離線資料狀態 */
(function () {
  "use strict";
  function $(id) { return document.getElementById(id); }
  function esc(s) { return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]; }); }
  function msg(id, t, cls) { var el = $(id); el.textContent = t || ""; el.className = "msg " + (cls || ""); }
  function api(method, url, body) {
    var o = { method: method, headers: {} };
    if (body !== undefined) { o.body = JSON.stringify(body); o.headers["Content-Type"] = "application/json"; }
    return fetch(url, o).then(function (r) {
      if (r.status === 401) { location.href = "/login?next=/offline"; throw new Error("請先登入"); }
      return r.json().catch(function () { return {}; }).then(function (j) { if (!r.ok) throw new Error(j.error || ("HTTP " + r.status)); return j; });
    });
  }
  function sleep(ms) { return new Promise(function (r) { setTimeout(r, ms); }); }
  function bar(id, done, total) { $(id).style.width = (total ? Math.min(100, done / total * 100) : 0) + "%"; }
  function mb(b) { return b >= 1e9 ? (b / 1e9).toFixed(2) + " GB" : (b / 1e6).toFixed(1) + " MB"; }
  function tw(iso) { if (!iso) return "—"; var d = new Date(Date.parse(iso) + 8 * 3600000); return d.toISOString().slice(0, 16).replace("T", " ") + "（台灣）"; }
  var busy = false;
  function lock(on) {
    busy = on;
    ["all", "db-run", "eph-run", "wx-run", "t-run"].forEach(function (id) { $(id).disabled = on; });
  }

  // ── 1. 資料庫 ──
  function runDb() {
    msg("db-msg", "檢查中…");
    return api("POST", "/api/update/check").then(function () { return api("GET", "/api/update/status"); }).then(function (s) {
      if (s.error) throw new Error("無法取得更新資訊：" + s.error);
      if (!s.db) throw new Error("更新來源沒有資料庫資訊");
      if (!s.db.update_available) { msg("db-msg", "已是最新（" + (s.db.version || "") + "）", "ok"); bar("db-bar", 1, 1); return; }
      msg("db-msg", "下載中（" + mb(s.db.download_size || 0) + "）…");
      return api("POST", "/api/update/db").then(function () {
        return (function poll() {
          return sleep(1000).then(function () { return api("GET", "/api/update/status"); }).then(function (s2) {
            var j = s2.job || {};
            bar("db-bar", j.done || 0, j.total || 0);
            if (j.running) { msg("db-msg", (j.phase || "") + " " + (j.total ? Math.round(j.done / j.total * 100) + "%" : "")); return poll(); }
            if (j.phase === "error") throw new Error(j.message || "下載失敗");
            msg("db-msg", j.message || "完成", "ok"); bar("db-bar", 1, 1);
          });
        })();
      });
    }).catch(function (e) { msg("db-msg", e.message, "bad"); throw e; });
  }

  // ── 2. 星歷 ──
  function runEph() {
    msg("eph-msg", "重抓中…");
    return api("POST", "/api/ephemeris/refresh", { source: "celestrak", what: "both" }).then(function () {
      return (function poll() {
        return sleep(1500).then(function () { return api("GET", "/api/ephemeris/status"); }).then(function (s) {
          var j = s.job || {};
          if (j.running) { msg("eph-msg", j.step || "重抓中…"); return poll(); }
          if (j.ok === false) throw new Error(j.message || j.step || "重抓失敗");
          msg("eph-msg", j.message || j.step || "完成", "ok");
        });
      })();
    }).catch(function (e) { msg("eph-msg", e.message, "bad"); throw e; });
  }

  // ── 共用：離線工作進度 ──
  function pollJob(msgId, barId, unit) {
    return (function poll() {
      return sleep(1000).then(function () { return api("GET", "/api/offline/status"); }).then(function (s) {
        var j = s.job;
        bar(barId, j.done, j.total);
        if (j.running) { msg(msgId, j.phase + "：" + j.done.toLocaleString() + " / " + j.total.toLocaleString() + " " + unit + (j.failed ? "（失敗 " + j.failed + "）" : "")); return poll(); }
        renderSummary(s.summary);
        if (j.ok === false) throw new Error(j.message);
        msg(msgId, j.message, j.failed ? "warn" : "ok");
      });
    })();
  }

  // ── 3. 雲量 ──
  function wxBody(est) { return { step: +$("wx-step").value, mask: +$("wx-mask").value, days: +$("wx-days").value, estimate: est, src: $("wx-src").value }; }
  function planText(p) {
    return "地面 POI " + p.targets.length + " 個（" + p.targets.map(esc).join("、") + "）・過頂 " + p.passes + " 次・網格 " + p.cells.toLocaleString() +
      " 格＋單點 " + p.points + " 個・約 " + p.est_minutes + " 分鐘" + (p.missing_sats.length ? "・<span style=\"color:#d29922\">資料庫沒有：" + p.missing_sats.map(esc).join("、") + "</span>" : "");
  }
  function estWx() {
    msg("wx-msg", "估算中…");
    return api("POST", "/api/offline/wx", wxBody(true)).then(function (p) { $("wx-plan").innerHTML = planText(p); msg("wx-msg", ""); })
      .catch(function (e) { msg("wx-msg", e.message, "bad"); });
  }
  function runWx() {
    msg("wx-msg", "規劃中…");
    return api("POST", "/api/offline/wx", wxBody(false)).then(function (r) {
      $("wx-plan").innerHTML = planText(r.plan);
      return pollJob("wx-msg", "wx-bar", "筆");
    }).catch(function (e) { msg("wx-msg", e.message, "bad"); throw e; });
  }

  // ── 4. 圖磚 ──
  var CATALOG = [];
  function renderLayers() {
    var html = [], last = "";
    CATALOG.forEach(function (l, i) {
      var g = l.kind + "・" + (l.group || "");
      if (g !== last) { html.push('<div class="g">' + esc(g) + "</div>"); last = g; }
      html.push('<label><input type="checkbox" class="t-l" value="' + i + '"> ' + esc(l.label) +
        ' <span class="muted">（最多第 ' + l.max + " 層" + (l.rect ? "・限定範圍" : "・全球") + (l.tiling === "geographic" ? "・EPSG:4326" : "") + "）</span></label>");
    });
    $("t-layers").innerHTML = html.join("") || '<span class="muted">沒有可用圖層</span>';
  }
  function tilesBody(est) {
    var bbox = $("t-bbox").value.split(/[,，\s]+/).map(Number);
    var layers = Array.prototype.map.call(document.querySelectorAll(".t-l:checked"), function (c) {
      var l = CATALOG[+c.value];
      return { url: l.url, tiling: l.tiling, label: l.label, rect: l.rect, max: l.max };
    });
    return { layers: layers, bbox: bbox, zmin: +$("t-zmin").value, zmax: +$("t-zmax").value, estimate: est };
  }
  function estTiles() {
    var b = tilesBody(true);
    if (!b.layers.length) { msg("t-msg", "請勾選圖層", "bad"); return Promise.resolve(); }
    return api("POST", "/api/offline/tiles", b).then(function (p) {
      msg("t-msg", "共 " + p.total.toLocaleString() + " 張（" + p.layers.map(function (l) { return l.label + " " + l.tiles.toLocaleString(); }).join("、") + "）" +
        (p.total > p.max ? "，超過上限 " + p.max.toLocaleString() + " 張" : ""), p.total > p.max ? "bad" : "ok");
    }).catch(function (e) { msg("t-msg", e.message, "bad"); });
  }
  function runTiles() {
    var b = tilesBody(false);
    if (!b.layers.length) { msg("t-msg", "未勾選圖層，略過", "warn"); return Promise.resolve(); }
    return api("POST", "/api/offline/tiles", b).then(function () { return pollJob("t-msg", "t-bar", "張"); })
      .catch(function (e) { msg("t-msg", e.message, "bad"); throw e; });
  }

  // ── 狀態 ──
  function renderSummary(s) {
    if (!s) return;
    var rows = [];
    var row = function (k, v) { rows.push("<tr><th style=\"width:170px\">" + k + "</th><td>" + v + "</td></tr>"); };
    row("資料目錄（複製這個）", esc(s.data_home || "—"));
    row("衛星資料庫", s.db ? esc(s.db.path) + "<br>" + mb(s.db.bytes) + "・更新於 " + tw(s.db.modified) + (s.db.inside_data ? "" : ' <span class="msg bad">不在資料目錄內（以 --db 指定），請另外複製</span>') : "—");
    row("星歷重抓", "TLE " + tw(s.ephemeris.gp_modified) + "・SATCAT " + tw(s.ephemeris.satcat_modified));
    var w = s.wx;
    row("雲量預報", w.files ? w.files.toLocaleString() + " 個地點・" + mb(w.bytes) + "・下載於 " + tw(w.fetched_oldest) + " ～ " + tw(w.fetched_newest) +
      "<br>預報有效至約 " + tw(w.valid_until) : '<span class="muted">尚未下載</span>');
    row("圖磚快取", s.tiles.files.toLocaleString() + " 張・" + mb(s.tiles.bytes) + "<br>" + esc(s.tiles.dir) + (s.tiles.inside_data ? "" : ' <span class="msg bad">不在資料目錄內（SATDASH_TILE_CACHE），請另外複製</span>'));
    row("自訂圖磚服務", s.custom_tiles ? "已設定（user_private\\custom_tiles.json）" : "未設定");
    row("地面 POI", s.pois.length ? s.pois.map(function (p) { return esc(p.name); }).join("、") : '<span class="msg warn">尚無 POI：雲量預報需要 POI（過頂預報中心點）</span>');
    row("網路", s.net_offline ? '<span class="msg warn">目前判定為離線（最近連線失敗）</span>' : "可連線");
    $("sum").innerHTML = "<tbody>" + rows.join("") + "</tbody>";
  }
  function loadSummary() { return api("GET", "/api/offline/status").then(function (s) { renderSummary(s.summary); if (s.job.running) lock(true); }); }

  // ── 綁定 ──
  function wrap(fn) { return function () { if (busy) return; lock(true); fn().catch(function () {}).then(function () { lock(false); loadSummary(); }); }; }
  $("db-run").onclick = wrap(runDb);
  $("eph-run").onclick = wrap(runEph);
  $("wx-est").onclick = estWx;
  $("wx-run").onclick = wrap(runWx);
  $("t-est").onclick = estTiles;
  $("t-run").onclick = wrap(runTiles);
  $("t-tw").onclick = function () { $("t-bbox").value = "119,21.5,122.5,25.5"; };
  $("cancel").onclick = function () { api("POST", "/api/offline/cancel").then(function () { msg("all-msg", "已送出中止（雲量與圖磚下載會在目前批次後停止）", "warn"); }); };
  $("all").onclick = wrap(function () {
    var steps = [["資料庫", runDb], ["星歷", runEph], ["雲量", runWx], ["圖磚", runTiles]], failed = [];
    return steps.reduce(function (p, s) {
      return p.then(function () { msg("all-msg", "執行中：" + s[0] + "…"); return s[1]().catch(function () { failed.push(s[0]); }); });
    }, Promise.resolve()).then(function () {
      msg("all-msg", failed.length ? "完成，但以下步驟失敗：" + failed.join("、") : "全部完成，可以關閉程式並複製 data 資料夾", failed.length ? "warn" : "ok");
    });
  });

  (window.NetTilesReady || Promise.resolve([])).then(function (c) { CATALOG = c || []; renderLayers(); });
  loadSummary().catch(function (e) { $("sum").innerHTML = '<tbody><tr><td class="msg bad">' + esc(e.message) + "</td></tr></tbody>"; });
})();
