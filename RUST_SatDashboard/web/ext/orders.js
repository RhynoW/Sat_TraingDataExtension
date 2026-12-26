/* 訂單管理頁（單機版專屬）。後端：/api/orders*（src/orders.rs）。
 * 「帶入拍攝排程」：把訂單寫進 localStorage atrdc_orders_to_tasking 後開 /tasking，排程頁讀取後清掉，並可把結果回寫 /api/orders/schedule。 */
(function () {
  "use strict";
  var $ = function (id) { return document.getElementById(id); };
  var ORDERS_IN = "atrdc_orders_to_tasking", FILTER_KEY = "atrdc_orders_filter_v1";
  var ST_LABEL = {}, ST_ALIAS = { "新建": "new", "已排程": "scheduled", "排程中": "scheduled", "已拍攝": "captured", "完成": "done", "取消": "cancelled" };
  var ST_COLOR = { new: "#58a6ff", scheduled: "#f2a73b", captured: "#d2a8ff", done: "#3fb950", cancelled: "#8b949e" };
  var orders = [], canEdit = false, cur = null, sel = {}, show = { new: 1, scheduled: 1, captured: 1, done: 0, cancelled: 0 };
  try { var f = JSON.parse(localStorage.getItem(FILTER_KEY) || "null"); if (f) show = f; } catch (e) {}

  function esc(s) { return String(s == null ? "" : s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  function status(msg, warn) { $("status").innerHTML = warn ? '<span class="warn">' + esc(msg) + "</span>" : esc(msg); }
  function today() { return new Date(Date.now() + 8 * 3600e3).toISOString().slice(0, 10); }
  function tw(t) { if (!t) return ""; var d = new Date(new Date(t).getTime() + 8 * 3600e3); return isNaN(d) ? "" : d.toISOString().slice(5, 16).replace("T", " "); }
  function isOpen(o) { return o.status === "new" || o.status === "scheduled"; }
  function api(method, url, body) {
    var o = { method: method, headers: {} };
    if (body !== undefined) { o.body = JSON.stringify(body); o.headers["Content-Type"] = "application/json"; }
    return fetch(url, o).then(function (r) { return r.json().then(function (j) { if (!r.ok) throw new Error(j.error || r.status); return j; }); });
  }

  // ── 地圖 ───────────────────────────────────────────────────────────────────
  Cesium.Ion.defaultAccessToken = "";
  var viewer = new Cesium.Viewer("cesium", {
    baseLayer: new Cesium.ImageryLayer(new Cesium.SingleTileImageryProvider({
      url: "/api/globe_texture/default", rectangle: Cesium.Rectangle.fromDegrees(-180, -90, 180, 90),
    })),
    terrainProvider: new Cesium.EllipsoidTerrainProvider(),
    baseLayerPicker: false, geocoder: false, homeButton: false, sceneModePicker: true, navigationHelpButton: false,
    animation: false, timeline: false, infoBox: false, selectionIndicator: true, fullscreenButton: false, sceneMode: Cesium.SceneMode.SCENE2D,
  });
  viewer.cesiumWidget.creditContainer.style.display = "none";
  window.ATRDC_VIEWER = viewer;
  var ds = new Cesium.CustomDataSource("orders");
  viewer.dataSources.add(ds);
  var fitted = false;
  function drawMap(list) {
    ds.entities.removeAll();
    list.forEach(function (o) {
      ds.entities.add({
        id: "o:" + o.id, position: Cesium.Cartesian3.fromDegrees(o.lon, o.lat),
        point: { pixelSize: cur && cur.id === o.id ? 12 : 8, color: Cesium.Color.fromCssColorString(ST_COLOR[o.status] || "#fff"),
                 outlineColor: Cesium.Color.BLACK, outlineWidth: 1 },
        label: { text: o.target, font: "12px Microsoft JhengHei", pixelOffset: new Cesium.Cartesian2(8, -8), fillColor: Cesium.Color.WHITE,
                 showBackground: true, backgroundColor: Cesium.Color.fromCssColorString("rgba(1,4,9,0.6)"),
                 horizontalOrigin: Cesium.HorizontalOrigin.LEFT, distanceDisplayCondition: new Cesium.DistanceDisplayCondition(0, 6e6) },
      });
    });
    if (!fitted && list.length) {
      fitted = true;
      var la = list.map(function (o) { return o.lat; }), lo = list.map(function (o) { return o.lon; });
      var pad = 3, r = Cesium.Rectangle.fromDegrees(Math.max(-180, Math.min.apply(null, lo) - pad), Math.max(-85, Math.min.apply(null, la) - pad),
        Math.min(180, Math.max.apply(null, lo) + pad), Math.min(85, Math.max.apply(null, la) + pad));
      viewer.camera.setView({ destination: r });
    } else if (!list.length && !fitted) {
      viewer.camera.setView({ destination: Cesium.Rectangle.fromDegrees(104, 16, 132, 43) });
    }
  }
  var h = new Cesium.ScreenSpaceEventHandler(viewer.scene.canvas);
  h.setInputAction(function (ev) {
    var pk = viewer.scene.pick(ev.position);
    if (pk && pk.id && String(pk.id.id).indexOf("o:") === 0) { edit(String(pk.id.id).slice(2)); return; }
    var c = viewer.camera.pickEllipsoid(ev.position, viewer.scene.globe.ellipsoid);
    if (!c || !canEdit) return;
    var g = Cesium.Cartographic.fromCartesian(c);
    $("f-lat").value = Cesium.Math.toDegrees(g.latitude).toFixed(4);
    $("f-lon").value = Cesium.Math.toDegrees(g.longitude).toFixed(4);
    status("已從地圖帶入座標（記得按" + (cur ? "「儲存」" : "「新增」") + "）。");
  }, Cesium.ScreenSpaceEventType.LEFT_CLICK);

  // ── 列表 ───────────────────────────────────────────────────────────────────
  function visible() {
    var q = $("q").value.trim().toLowerCase();
    return orders.filter(function (o) {
      if (!show[o.status]) return false;
      if (!q) return true;
      return [o.id, o.customer, o.target, o.notes].join(" ").toLowerCase().indexOf(q) >= 0;
    }).sort(function (a, b) {
      var ao = isOpen(a) ? 0 : 1, bo = isOpen(b) ? 0 : 1;
      return ao - bo || a.priority - b.priority || (a.due || "9999").localeCompare(b.due || "9999") || a.id.localeCompare(b.id);
    });
  }
  function renderFilters() {
    var cnt = {};
    orders.forEach(function (o) { cnt[o.status] = (cnt[o.status] || 0) + 1; });
    $("filters").innerHTML = '<span class="hint">顯示：</span>' + Object.keys(ST_LABEL).map(function (k) {
      return '<label class="chip"><input type="checkbox" data-f="' + k + '"' + (show[k] ? " checked" : "") + '><span class="tag s-' + k + '">' + ST_LABEL[k] + "</span> " + (cnt[k] || 0) + "</label>";
    }).join("");
    var late = orders.filter(function (o) { return isOpen(o) && o.due && o.due < today(); }).length;
    var soon = orders.filter(function (o) { return isOpen(o) && o.due && o.due >= today() && o.due <= new Date(Date.now() + 8 * 3600e3 + 3 * 86400e3).toISOString().slice(0, 10); }).length;
    $("kpi").innerHTML = "<div><b>" + orders.length + "</b><span>全部訂單</span></div>" +
      "<div><b>" + orders.filter(isOpen).length + "</b><span>未結案（新建＋已排程）</span></div>" +
      "<div><b>" + (cnt.scheduled || 0) + "</b><span>已排程</span></div>" +
      '<div><b class="' + (late ? "late" : "") + '">' + late + "</b><span>已逾期</span></div>" +
      "<div><b>" + soon + "</b><span>3 天內到期</span></div>";
  }
  function render() {
    renderFilters();
    var list = visible();
    $("rows").innerHTML = list.map(function (o) {
      var late = isOpen(o) && o.due && o.due < today();
      var p = o.plan;
      return '<tr class="ck' + (cur && cur.id === o.id ? " sel" : "") + '" data-id="' + esc(o.id) + '">' +
        '<td><input type="checkbox" data-s="' + esc(o.id) + '"' + (sel[o.id] ? " checked" : "") + "></td>" +
        "<td>" + esc(o.id) + "</td><td>" + esc(o.customer) + "</td><td>" + esc(o.target) + "</td>" +
        '<td class="num">' + o.lat.toFixed(4) + '</td><td class="num">' + o.lon.toFixed(4) + "</td>" +
        '<td class="' + (late ? "late" : "") + '">' + esc(o.due) + (late ? " 逾期" : "") + '</td><td class="num">' + o.priority + "</td>" +
        '<td class="num">' + (o.max_cloud != null ? o.max_cloud + "%" : "") + '</td><td class="num">' + (o.max_gsd_m != null ? o.max_gsd_m + " m" : "") + "</td>" +
        '<td><span class="tag s-' + o.status + '">' + (ST_LABEL[o.status] || o.status) + "</span></td>" +
        "<td>" + (p ? esc(p.sat_label) + " " + tw(p.t) + (p.cloud != null ? "・雲 " + p.cloud + "%" : "") : "") + "</td>" +
        '<td class="hint">' + esc(String(o.updated_at || "").slice(5, 16).replace("T", " ")) + "</td></tr>";
    }).join("") || '<tr><td colspan="13" class="hint">沒有符合條件的訂單。' + (canEdit ? "在左側輸入後按「新增」，或匯入 CSV／JSON。" : "") + "</td></tr>";
    var n = Object.keys(sel).filter(function (k) { return sel[k]; }).length;
    $("sel-n").textContent = n ? "已勾選 " + n + " 筆" : "";
    $("ck-all").checked = list.length > 0 && list.every(function (o) { return sel[o.id]; });
    drawMap(list);
  }
  $("filters").addEventListener("change", function (e) {
    var k = e.target.dataset.f; if (!k) return;
    show[k] = e.target.checked ? 1 : 0;
    try { localStorage.setItem(FILTER_KEY, JSON.stringify(show)); } catch (er) {}
    render();
  });
  $("q").addEventListener("input", render);
  $("rows").addEventListener("click", function (e) {
    if (e.target.dataset.s != null) { sel[e.target.dataset.s] = e.target.checked; render(); return; }
    var tr = e.target.closest("tr[data-id]"); if (tr) edit(tr.dataset.id);
  });
  $("ck-all").onchange = function () { var on = this.checked; visible().forEach(function (o) { sel[o.id] = on; }); render(); };

  // ── 表單 ───────────────────────────────────────────────────────────────────
  function numOrNull(v) { return v === "" || v == null ? null : +v; }
  function formObj() {
    return {
      id: cur ? cur.id : "", customer: $("f-customer").value, target: $("f-target").value,
      lat: +$("f-lat").value, lon: +$("f-lon").value, due: $("f-due").value, priority: +$("f-pri").value,
      max_cloud: numOrNull($("f-cloud").value), max_gsd_m: numOrNull($("f-gsd").value), status: $("f-status").value, notes: $("f-notes").value,
    };
  }
  function fill(o) {
    cur = o;
    $("f-title").textContent = o ? "編輯訂單 " + o.id : "新增訂單";
    $("f-id").value = o ? o.id : "";
    $("f-customer").value = o ? o.customer : ""; $("f-target").value = o ? o.target : "";
    $("f-lat").value = o ? o.lat : ""; $("f-lon").value = o ? o.lon : "";
    $("f-due").value = o ? o.due : ""; $("f-pri").value = o ? o.priority : 3;
    $("f-cloud").value = o && o.max_cloud != null ? o.max_cloud : ""; $("f-gsd").value = o && o.max_gsd_m != null ? o.max_gsd_m : "";
    $("f-status").value = o ? o.status : "new"; $("f-notes").value = o ? o.notes : "";
    $("btn-save").textContent = o ? "儲存" : "新增";
    $("btn-del").disabled = !o || !canEdit;
    $("hist").innerHTML = o && o.history && o.history.length ? o.history.slice().reverse().map(function (x) {
      return esc(String(x.t).slice(0, 16).replace("T", " ")) + "　" + esc(x.by) + "　" + esc(x.action);
    }).join("<br>") : "（選取訂單後顯示）";
    var p = o && o.plan;
    $("plan-box").innerHTML = p ? '<h3>最近排程</h3><div class="hint">' + esc(p.sat_label) + "（NORAD " + esc(p.norad_id) + "）<br>預計 " + tw(p.t) + " 台灣時間" +
      (p.cloud != null ? "・雲量預報 " + p.cloud + "%" : "") + (p.off_nadir != null ? "・離天底角 " + (+p.off_nadir).toFixed(1) + "°" : "") +
      (p.gsd_m != null ? "・GSD 約 " + (+p.gsd_m).toFixed(2) + " m" : "") + "<br>模擬於 " + esc(String(p.planned_at || "").slice(0, 16).replace("T", " ")) + "</div>" : "";
    render();
  }
  function edit(id) { var o = orders.filter(function (x) { return x.id === id; })[0]; if (o) fill(o); }
  $("btn-clear").onclick = function () { fill(null); status(""); };
  $("btn-save").onclick = function () {
    var o = formObj();
    if (!o.target.trim()) { status("請輸入目標名稱", true); return; }
    if ($("f-lat").value === "" || $("f-lon").value === "") { status("請輸入緯度與經度（也可點地圖帶入）", true); return; }
    var req = cur ? api("PUT", "/api/orders/" + encodeURIComponent(cur.id), o) : api("POST", "/api/orders", o);
    req.then(function (j) { status((cur ? "已儲存 " : "已新增 ") + j.order.id); return load(j.order.id); })
      .catch(function (e) { status("儲存失敗：" + e.message, true); });
  };
  $("btn-del").onclick = function () {
    if (!cur || !confirm("確定刪除訂單 " + cur.id + "「" + cur.target + "」？刪除後無法復原（可先匯出備份）。")) return;
    var id = cur.id;
    api("DELETE", "/api/orders/" + encodeURIComponent(id)).then(function () { delete sel[id]; status("已刪除 " + id); fill(null); return load(); })
      .catch(function (e) { status("刪除失敗：" + e.message, true); });
  };

  // ── 批次狀態、帶入排程 ───────────────────────────────────────────────────────
  function selected() { return orders.filter(function (o) { return sel[o.id]; }); }
  $("batch-status").onchange = function () {
    var st = this.value; this.value = "";
    var list = selected();
    if (!st || !list.length) { if (st) status("請先勾選訂單", true); return; }
    var chain = Promise.resolve(), n = 0;
    list.forEach(function (o) {
      chain = chain.then(function () { var b = JSON.parse(JSON.stringify(o)); b.status = st; return api("PUT", "/api/orders/" + encodeURIComponent(o.id), b).then(function () { n++; }); });
    });
    chain.then(function () { status("已把 " + n + " 筆改為「" + ST_LABEL[st] + "」"); return load(cur && cur.id); })
      .catch(function (e) { status("更新失敗（已完成 " + n + " 筆）：" + e.message, true); load(cur && cur.id); });
  };
  $("btn-task").onclick = function () {
    var list = selected();
    if (!list.length) list = visible().filter(isOpen);
    if (!list.length) { status("沒有可帶入的訂單（勾選訂單，或讓列表中有新建／已排程的訂單）", true); return; }
    if (list.length > 60 && !confirm("拍攝排程最多 60 個目標，將只帶入前 60 筆（依優先序與截止日排序）。繼續？")) return;
    try {
      localStorage.setItem(ORDERS_IN, JSON.stringify({ at: new Date().toISOString(), orders: list.slice(0, 60).map(function (o) {
        return { id: o.id, name: o.target, lat: o.lat, lon: o.lon, max_cloud: o.max_cloud, max_gsd_m: o.max_gsd_m };
      }) }));
    } catch (e) { status("無法寫入瀏覽器儲存空間：" + e.message, true); return; }
    location.href = "/tasking";
  };

  // ── 匯入／匯出 ───────────────────────────────────────────────────────────────
  function csvRows(text) {
    var rows = [], row = [], f = "", q = false;
    for (var i = 0; i < text.length; i++) {
      var c = text[i];
      if (q) { if (c === '"') { if (text[i + 1] === '"') { f += '"'; i++; } else q = false; } else f += c; continue; }
      if (c === '"') q = true;
      else if (c === ",") { row.push(f); f = ""; }
      else if (c === "\n" || c === "\r") { if (c === "\r" && text[i + 1] === "\n") i++; row.push(f); f = ""; if (row.some(function (x) { return x.trim() !== ""; })) rows.push(row); row = []; }
      else f += c;
    }
    row.push(f); if (row.some(function (x) { return x.trim() !== ""; })) rows.push(row);
    return rows;
  }
  var COLS = {
    id: /^(id|編號|訂單編號)$/, customer: /^(customer|客戶)$/, target: /^(target|name|目標|目標名稱|名稱)$/, lat: /^(lat|latitude|緯度)$/,
    lon: /^(lon|lng|long|longitude|經度)$/, due: /^(due|截止日|截止日期|deadline)$/, priority: /^(priority|優先|優先序)$/,
    max_cloud: /^(maxcloud|cloud|雲量上限|雲量)$/, max_gsd_m: /^(maxgsdm|maxgsd|gsd|gsd需求)$/, status: /^(status|狀態)$/, notes: /^(notes|note|備註)$/,
  };
  function parseCsvOrders(text) {
    var rows = csvRows(text.replace(/^\ufeff/, ""));
    if (rows.length < 2) throw new Error("CSV 至少需要標題列與一列資料");
    var head = rows[0].map(function (x) { return x.trim().toLowerCase().replace(/[\s_()（）%°]/g, ""); }), idx = {};
    Object.keys(COLS).forEach(function (k) { for (var j = 0; j < head.length; j++) if (COLS[k].test(head[j])) { idx[k] = j; break; } });
    if (idx.lat == null || idx.lon == null || idx.target == null) throw new Error("找不到目標／緯度／經度欄（欄名可用 target、lat、lon 或 目標、緯度、經度）");
    return rows.slice(1).map(function (r) {
      var g = function (k) { return idx[k] == null ? "" : String(r[idx[k]] || "").trim(); };
      var st = g("status"); st = ST_ALIAS[st] || st.toLowerCase() || "new";
      return { id: g("id"), customer: g("customer"), target: g("target"), lat: parseFloat(g("lat")), lon: parseFloat(g("lon")),
               due: g("due").replace(/\//g, "-"), priority: parseInt(g("priority"), 10) || 3,
               max_cloud: g("max_cloud") === "" ? null : parseFloat(g("max_cloud")), max_gsd_m: g("max_gsd_m") === "" ? null : parseFloat(g("max_gsd_m")),
               status: st, notes: g("notes") };
    });
  }
  $("btn-imp").onclick = function () { $("file-imp").click(); };
  $("file-imp").onchange = function () {
    var f = this.files && this.files[0]; this.value = "";
    if (!f) return;
    var mode = $("imp-mode").value;
    var rd = new FileReader();
    rd.onload = function () {
      var list;
      try {
        var t = String(rd.result || "").replace(/^\ufeff/, "");
        if (/^\s*[\[{]/.test(t)) { var j = JSON.parse(t); list = Array.isArray(j) ? j : j.orders; if (!Array.isArray(list)) throw new Error("JSON 需為陣列或含 orders 陣列"); }
        else list = parseCsvOrders(t);
      } catch (e) { status("「" + f.name + "」解析失敗：" + e.message, true); return; }
      if (mode === "replace" && !confirm("「取代全部」會先清空現有 " + orders.length + " 筆訂單再匯入 " + list.length + " 筆。確定？")) return;
      api("POST", "/api/orders/import", { orders: list, mode: mode }).then(function (r) {
        status("「" + f.name + "」：新增 " + r.added + " 筆、更新 " + r.updated + " 筆" + (r.errors.length ? "\n略過：" + r.errors.join("\n") : ""), r.errors.length > 0);
        return load();
      }).catch(function (e) { status("匯入失敗：" + e.message, true); });
    };
    rd.readAsText(f, "utf-8");
  };
  $("btn-csv").onclick = function () { location.href = "/api/orders/export?fmt=csv"; };
  $("btn-json").onclick = function () { location.href = "/api/orders/export?fmt=json"; };

  // ── 載入 ───────────────────────────────────────────────────────────────────
  function load(keepId) {
    return fetch("/api/orders").then(function (r) { return r.json(); }).then(function (j) {
      orders = j.orders || []; canEdit = !!j.can_edit;
      if (!Object.keys(ST_LABEL).length) {
        j.statuses.forEach(function (s) { ST_LABEL[s.key] = s.label; });
        $("f-status").innerHTML = j.statuses.map(function (s) { return '<option value="' + s.key + '">' + s.label + "</option>"; }).join("");
        $("batch-status").innerHTML = '<option value="">勾選的訂單改為…</option>' + j.statuses.map(function (s) { return '<option value="' + s.key + '">' + s.label + "</option>"; }).join("");
      }
      ["btn-save", "btn-imp", "batch-status"].forEach(function (id) { $(id).disabled = !canEdit; });
      $("path-hint").textContent = "資料檔：" + j.path + (j.broken ? "（格式錯誤，已停止寫入）" : "");
      if (!canEdit) status("目前帳號只有檢視權限；新增、修改與匯入需要編輯者以上。", true);
      var k = keepId && orders.filter(function (o) { return o.id === keepId; })[0];
      fill(k || null);
    }).catch(function (e) { status("載入訂單失敗：" + e.message, true); });
  }
  load();
})();
