/* 拍攝排程模擬頁（單機版專屬）：多目標 × Vantor 光學衛星，每顆衛星每天限拍 N 張、雲量／離天底角／日照門檻、價格等級最低。
 * 後端：/api/tasking/config、/api/tasking/plan、/api/tasking/compare、/api/tasking/sat_lookup（src/tasking.rs）
 * 自選衛星存 localStorage（CUSTOM_KEY）；設定檔 JSON（format = CFG_FORMAT）包含條件、衛星、自選衛星、目標清單。
 * 訂單管理頁「帶入排程」：localStorage ORDERS_IN = {orders:[{id,name,lat,lon}]}，目標名稱以「訂單編號 目標」開頭，可回寫排程結果。 */
(function () {
  "use strict";
  var $ = function (id) { return document.getElementById(id); };
  var cfg = null, res = null, cmp = null, tab = "sched", selPort = -1;
  var COL = { scheduled: "#3fb950", conflict: "#f2a73b", cloudy: "#8b949e", no_cloud: "#8b949e", night: "#f85149", no_pass: "#f85149" };
  var ST_TXT = { scheduled: "已排入", conflict: "名額不足", cloudy: "雲量過高", no_cloud: "無雲量預報", night: "僅夜間過頂", no_pass: "無符合角度過頂",
                 ok: "可拍", night_o: "夜間" };
  var OPP_TXT = { ok: "可拍", night: "夜間", cloudy: "雲量過高", no_cloud: "無雲量預報" };
  var CONF_TXT = { high: "高", mid: "中", low: "低" };
  var MAX_PORTS = 60, MAX_CUSTOM = 20;
  var CUSTOM_KEY = "atrdc_tasking_custom_v1", CFG_FORMAT = "atrdc-tasking-settings", ORDERS_IN = "atrdc_orders_to_tasking";
  var custom = [], orderMap = null;   // orderMap：目標名稱 → 訂單編號（從訂單頁帶入時才有）
  try { custom = JSON.parse(localStorage.getItem(CUSTOM_KEY) || "[]") || []; } catch (e) { custom = []; }
  var SAT_COLORS = ["#ff9f1a", "#21d4fd", "#ff5ccd", "#b9f227", "#ffd600", "#a78bfa", "#ff6b6b", "#4ade80", "#38bdf8", "#f472b6"];

  function esc(s) { return String(s == null ? "" : s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  function status(msg, warn) { $("status").innerHTML = warn ? '<span class="warn">' + esc(msg) + "</span>" : esc(msg); }

  // ── 目標清單 ───────────────────────────────────────────────────────────────
  function portsText(list) { return list.map(function (p) { return p.name + "," + p.lat + "," + p.lon; }).join("\n"); }
  function parsePorts() {
    var out = [], bad = [];
    $("ports").value.split(/\r?\n/).forEach(function (line, i) {
      line = line.trim();
      if (!line || line.charAt(0) === "#") return;
      var a = line.split(/[,，\t]/).map(function (x) { return x.trim(); });
      var lat = parseFloat(a[1]), lon = parseFloat(a[2]);
      if (a.length < 3 || !a[0] || !isFinite(lat) || !isFinite(lon)) { bad.push(i + 1); return; }
      out.push({ name: a[0], lat: lat, lon: lon });
    });
    return { list: out, bad: bad };
  }
  function updateCount() {
    var p = parsePorts();
    $("port-count").textContent = p.list.length + " 個" + (p.bad.length ? "（第 " + p.bad.join("、") + " 行格式錯誤）" : "");
    drawPorts(p.list);
  }

  // ── 匯入 CSV／KML ───────────────────────────────────────────────────────────
  function csvRows(text) {
    var rows = [], row = [], f = "", q = false;
    for (var i = 0; i < text.length; i++) {
      var ch = text.charAt(i);
      if (q) {
        if (ch === '"') { if (text.charAt(i + 1) === '"') { f += '"'; i++; } else q = false; } else f += ch;
      } else if (ch === '"') q = true;
      else if (ch === "," || ch === "，" || ch === "\t" || ch === ";") { row.push(f.trim()); f = ""; }
      else if (ch === "\n" || ch === "\r") {
        if (ch === "\r" && text.charAt(i + 1) === "\n") i++;
        row.push(f.trim()); f = "";
        if (row.some(function (x) { return x !== ""; })) rows.push(row);
        row = [];
      } else f += ch;
    }
    row.push(f.trim());
    if (row.some(function (x) { return x !== ""; })) rows.push(row);
    return rows;
  }
  // CSV：有標題列時依欄名找名稱／緯度／經度；沒有標題列時取「名稱,緯度,經度」或「緯度,經度」
  function parseCsv(text) {
    var rows = csvRows(text.replace(/^\ufeff/, "")), out = [], bad = 0;
    if (!rows.length) return { list: out, bad: 0 };
    var num = function (x) { return x !== "" && isFinite(+x); };
    var head = rows[0].map(function (x) { return x.toLowerCase().replace(/[\s_()（）°]/g, ""); });
    var find = function (re) { for (var k = 0; k < head.length; k++) if (re.test(head[k])) return k; return -1; };
    var ci = { name: -1, lat: -1, lon: -1 }, start = 0;
    if (!rows[0].some(num) || (rows[0].length > 2 && !num(rows[0][1]) && !num(rows[0][2]))) {
      ci.lat = find(/^(lat|latitude|緯度|y)/); ci.lon = find(/^(lon|lng|long|longitude|經度|x)/);
      ci.name = find(/^(name|名稱|港口|目標|地點|title|label)/);
      if (ci.lat < 0 || ci.lon < 0) return { list: out, bad: rows.length, msg: "找不到緯度／經度欄（欄名可用 lat、lon、緯度、經度）" };
      start = 1;
    } else if (rows[0].length >= 3 && !num(rows[0][0])) { ci = { name: 0, lat: 1, lon: 2 }; }
    else { ci = { name: -1, lat: 0, lon: 1 }; }
    for (var r = start; r < rows.length; r++) {
      var a = rows[r], lat = parseFloat(a[ci.lat]), lon = parseFloat(a[ci.lon]);
      if (!isFinite(lat) || !isFinite(lon) || Math.abs(lat) > 85 || Math.abs(lon) > 180) { bad++; continue; }
      out.push({ name: (ci.name >= 0 && a[ci.name]) || ("目標" + (r - start + 1)), lat: lat, lon: lon });
    }
    return { list: out, bad: bad };
  }
  // KML：讀每個 Placemark 的點；多邊形／線取頂點平均當代表點
  function parseKml(text) {
    var doc = new DOMParser().parseFromString(text, "application/xml"), out = [], bad = 0;
    if (doc.getElementsByTagName("parsererror").length) return { list: out, bad: 0, msg: "KML 格式錯誤" };
    var pms = doc.getElementsByTagNameNS("*", "Placemark");
    for (var i = 0; i < pms.length; i++) {
      var pm = pms[i], nm = pm.getElementsByTagNameNS("*", "name")[0];
      var co = pm.getElementsByTagNameNS("*", "coordinates")[0];
      if (!co) { bad++; continue; }
      var pts = co.textContent.trim().split(/\s+/).map(function (t) { var v = t.split(","); return [parseFloat(v[0]), parseFloat(v[1])]; })
        .filter(function (v) { return isFinite(v[0]) && isFinite(v[1]); });
      if (!pts.length) { bad++; continue; }
      if (pts.length > 2 && pts[0][0] === pts[pts.length - 1][0] && pts[0][1] === pts[pts.length - 1][1]) pts.pop();   // 封閉環去掉重複的終點
      var lon = pts.reduce(function (a, v) { return a + v[0]; }, 0) / pts.length, lat = pts.reduce(function (a, v) { return a + v[1]; }, 0) / pts.length;
      out.push({ name: (nm && nm.textContent.trim()) || ("目標" + (i + 1)), lat: +lat.toFixed(5), lon: +lon.toFixed(5) });
    }
    return { list: out, bad: bad };
  }
  function importText(name, text) {
    var low = name.toLowerCase();
    if (/\.kmz$/.test(low)) return { msg: "「" + name + "」：不支援 KMZ（壓縮檔），請先解壓縮後匯入其中的 doc.kml", warn: true };
    var r = /\.kml$/.test(low) || /^\s*<\?xml|<kml[\s>]/i.test(text.slice(0, 300)) ? parseKml(text) : parseCsv(text);
    if (r.msg) return { msg: "「" + name + "」失敗：" + r.msg, warn: true };
    var cur = parsePorts().list, seen = {};
    var key = function (p) { return p.lat.toFixed(4) + "," + p.lon.toFixed(4); };
    cur.forEach(function (p) { seen[key(p)] = 1; });
    var add = [], dup = 0, over = 0;
    r.list.forEach(function (p) {
      if (seen[key(p)]) { dup++; return; }
      if (cur.length + add.length >= MAX_PORTS) { over++; return; }
      seen[key(p)] = 1;
      add.push({ name: p.name.replace(/[,，\t\r\n]+/g, " ").replace(/\s+/g, " ").trim(), lat: p.lat, lon: p.lon });
    });
    if (add.length) {
      var v = $("ports").value.replace(/\s+$/, "");
      $("ports").value = (v ? v + "\n" : "") + portsText(add);
      res = null; cmp = null; updateCount();
    }
    var msg = "「" + name + "」：新增 " + add.length + " 個" + (dup ? "，略過重複座標 " + dup + " 個" : "") +
      (r.bad ? "，無法解析 " + r.bad + " 筆" : "") + (over ? "，超過上限 " + MAX_PORTS + " 個未加入 " + over + " 個" : "");
    return { msg: msg, warn: !add.length || over > 0 || r.bad > 0 };
  }
  // 依序讀檔（多檔時逐一合併，狀態列列出每個檔案的結果）
  function importFiles(files) {
    var list = Array.prototype.slice.call(files || []), msgs = [], warn = false;
    (function next() {
      if (!list.length) { if (msgs.length) status("匯入" + msgs.join("\n"), warn); return; }
      var f = list.shift(), rd = new FileReader();
      rd.onload = function () { var r = importText(f.name, String(rd.result || "")); msgs.push(r.msg); warn = warn || r.warn; next(); };
      rd.onerror = function () { msgs.push("「" + f.name + "」無法讀取"); warn = true; next(); };
      rd.readAsText(f, "utf-8");
    })();
  }

  // ── 衛星表（內建 Vantor ＋ 自選）────────────────────────────────────────────
  function tierOpts(t) {
    var o = "";
    for (var k = 1; k <= 9; k++) o += '<option value="' + k + '"' + (k === t ? " selected" : "") + ">" + k + "</option>";
    return o;
  }
  function saveCustom() { try { localStorage.setItem(CUSTOM_KEY, JSON.stringify(custom)); } catch (e) {} }
  function renderSats() {
    var rows = cfg.sats.map(function (s) {
      return '<tr><td><input type="checkbox" data-n="' + s.norad_id + '"' + (s.in_index ? " checked" : " disabled") + "></td>" +
        "<td>" + esc(s.label) + (s.in_index ? "" : ' <span class="hint">（資料庫無 TLE）</span>') + '</td><td class="num">' + s.gsd_m.toFixed(2) + " m</td>" +
        '<td><select data-tier="' + s.norad_id + '">' + tierOpts(s.tier) + "</select></td><td></td></tr>";
    });
    custom.forEach(function (c, k) {
      rows.push('<tr><td><input type="checkbox" data-c="' + k + '"' + (c.enabled !== false ? " checked" : "") + "></td>" +
        "<td>" + esc(c.label || ("NORAD " + c.norad)) + ' <span class="hint">#' + c.norad + "・自選" + (c.in_index === false ? "・無 TLE" : "") + "</span></td>" +
        '<td class="num">' + (+c.gsd_m).toFixed(2) + " m</td>" +
        '<td><select data-ctier="' + k + '">' + tierOpts(c.tier || 3) + '</select></td><td><button data-cdel="' + k + '" title="移除" style="padding:0 6px">✕</button></td></tr>');
    });
    $("sats").innerHTML = rows.join("");
  }
  function satReq() {
    return cfg.sats.map(function (s) {
      var cb = document.querySelector('input[data-n="' + s.norad_id + '"]');
      return { norad: s.norad_id, enabled: !!(cb && cb.checked), tier: +document.querySelector('select[data-tier="' + s.norad_id + '"]').value };
    });
  }
  function customReq() {
    return custom.map(function (c) { return { norad: c.norad, label: c.label || "", gsd_m: +c.gsd_m, h0_km: c.h0_km ? +c.h0_km : null, tier: c.tier || 3, enabled: c.enabled !== false }; });
  }
  $("sats").addEventListener("change", function (e) {
    var t = e.target;
    if (t.dataset.c != null) { custom[+t.dataset.c].enabled = t.checked; saveCustom(); }
    if (t.dataset.ctier != null) { custom[+t.dataset.ctier].tier = +t.value; saveCustom(); }
    res = null; cmp = null;
  });
  $("sats").addEventListener("click", function (e) {
    var b = e.target.closest("button[data-cdel]"); if (!b) return;
    custom.splice(+b.dataset.cdel, 1); saveCustom(); renderSats(); res = null; cmp = null;
  });
  var lookup = null;
  function csMsg(m, warn) { $("cs-msg").innerHTML = warn ? '<span class="warn">' + esc(m) + "</span>" : esc(m); }
  $("cs-look").onclick = function () {
    var n = parseInt($("cs-norad").value, 10);
    if (!(n > 0)) { csMsg("請輸入 NORAD 編號", true); return; }
    fetch("/api/tasking/sat_lookup?norad=" + n).then(function (r) { return r.json(); }).then(function (j) {
      lookup = j;
      if (!j.found) { csMsg("資料庫找不到 NORAD " + n + "（可先在「衛星管理」加入 TLE）", true); return; }
      if (j.mean_alt_km && !$("cs-h0").value) $("cs-h0").value = Math.round(j.mean_alt_km);
      csMsg("找到：" + j.name + (j.in_index ? "・TLE 時刻 " + String(j.tle_epoch).slice(0, 10) : "・無可用 TLE，無法計算過頂") +
        (j.mean_alt_km ? "・平均高度 " + j.mean_alt_km + " km" : "") + "。請填天底 GSD 後按「新增衛星」。", !j.in_index);
    }).catch(function (e) { csMsg("查詢失敗：" + e.message, true); });
  };
  $("cs-add").onclick = function () {
    var n = parseInt($("cs-norad").value, 10), g = parseFloat($("cs-gsd").value), h = parseFloat($("cs-h0").value);
    if (!(n > 0)) { csMsg("請輸入 NORAD 編號", true); return; }
    if (!(g >= 0.05 && g <= 100)) { csMsg("天底 GSD 需在 0.05～100 m", true); return; }
    if (h && !(h >= 150 && h <= 2000)) { csMsg("高度需在 150～2000 km", true); return; }
    if (cfg.sats.some(function (s) { return s.norad_id === n; })) { csMsg("NORAD " + n + " 已在內建清單，直接勾選即可", true); return; }
    if (custom.some(function (c) { return c.norad === n; })) { csMsg("NORAD " + n + " 已經加入", true); return; }
    if (custom.length >= MAX_CUSTOM) { csMsg("自選衛星最多 " + MAX_CUSTOM + " 顆", true); return; }
    var lk = lookup && lookup.norad_id === n ? lookup : null;
    custom.push({ norad: n, label: (lk && lk.name) || "", gsd_m: g, h0_km: h || (lk && lk.mean_alt_km) || null, tier: 3, enabled: true,
                  in_index: lk ? !!lk.in_index : undefined });
    saveCustom(); renderSats(); res = null; cmp = null;
    $("cs-norad").value = ""; $("cs-gsd").value = ""; $("cs-h0").value = ""; lookup = null;
    csMsg("已加入 NORAD " + n + "。價格等級預設 3，可在上表調整。");
  };

  // ── 設定檔（JSON）：條件＋衛星＋自選衛星＋目標清單 ─────────────────────────────
  function settingsObj() {
    return {
      format: CFG_FORMAT, version: 1, saved_at: new Date().toISOString(),
      params: { start: $("p-start").value, days: +$("p-days").value, per_day: +$("p-perday").value, max_cloud: +$("p-cloud").value,
                max_off_nadir: +$("p-off").value, min_sun_el: +$("p-sun").value, allow_missing_cloud: $("p-allow").checked, cloud_src: $("p-src").value },
      sats: satReq(), custom_sats: customReq(), targets: parsePorts().list,
    };
  }
  function applySettings(o) {
    if (!o || o.format !== CFG_FORMAT) throw new Error("不是拍攝排程設定檔（format 應為 " + CFG_FORMAT + "）");
    var p = o.params || {}, warn = [];
    var setv = function (id, v) { if (v != null && v !== "") $(id).value = v; };
    if (p.start) {
      var today = new Date(Date.now() + 8 * 3600e3).toISOString().slice(0, 10);
      if (p.start >= today) setv("p-start", p.start); else warn.push("起始日 " + p.start + " 已過，保留目前的日期");
    }
    setv("p-days", p.days); setv("p-perday", p.per_day); setv("p-cloud", p.max_cloud); setv("p-off", p.max_off_nadir); setv("p-sun", p.min_sun_el);
    if (p.allow_missing_cloud != null) $("p-allow").checked = !!p.allow_missing_cloud;
    if (p.cloud_src && [].some.call($("p-src").options, function (x) { return x.value === p.cloud_src; })) { $("p-src").value = p.cloud_src; srcNote(); }
    renderSats();
    (o.sats || []).forEach(function (x) {
      var cb = document.querySelector('input[data-n="' + x.norad + '"]'), sel = document.querySelector('select[data-tier="' + x.norad + '"]');
      if (cb && !cb.disabled) cb.checked = x.enabled !== false;
      if (sel && x.tier) sel.value = x.tier;
    });
    if (Array.isArray(o.custom_sats)) {
      custom = o.custom_sats.filter(function (c) { return c && c.norad > 0 && c.gsd_m > 0; }).slice(0, MAX_CUSTOM)
        .map(function (c) { return { norad: +c.norad, label: c.label || "", gsd_m: +c.gsd_m, h0_km: c.h0_km || null, tier: c.tier || 3, enabled: c.enabled !== false }; });
      saveCustom();
      var keep = satReq();
      renderSats();
      keep.forEach(function (x) {   // renderSats 會重畫內建衛星，套回剛才的勾選／等級
        var cb = document.querySelector('input[data-n="' + x.norad + '"]'), sel = document.querySelector('select[data-tier="' + x.norad + '"]');
        if (cb && !cb.disabled) cb.checked = x.enabled; if (sel) sel.value = x.tier;
      });
    }
    if (Array.isArray(o.targets) && o.targets.length) {
      var t = o.targets.filter(function (x) { return x && isFinite(x.lat) && isFinite(x.lon); });
      if (t.length > MAX_PORTS) { warn.push("目標 " + t.length + " 個，只取前 " + MAX_PORTS + " 個"); t = t.slice(0, MAX_PORTS); }
      $("ports").value = portsText(t.map(function (x) { return { name: String(x.name || "目標").replace(/[,，\t\r\n]+/g, " ").trim(), lat: +x.lat, lon: +x.lon }; }));
    }
    res = null; cmp = null; updateCount(); drawPorts(parsePorts().list);
    return warn;
  }
  function stamp() { var d = new Date(Date.now() + 8 * 3600e3).toISOString(); return d.slice(0, 10).replace(/-/g, "") + "_" + d.slice(11, 16).replace(":", ""); }
  $("btn-cfg-out").onclick = function () {
    download(new Blob([JSON.stringify(settingsObj(), null, 2)], { type: "application/json" }), "拍攝排程設定_" + stamp() + ".json");
  };
  $("btn-cfg-in").onclick = function () { $("file-cfg").click(); };
  $("file-cfg").onchange = function () {
    var f = this.files && this.files[0]; this.value = "";
    if (!f) return;
    var rd = new FileReader();
    rd.onload = function () {
      try {
        var w = applySettings(JSON.parse(String(rd.result || "").replace(/^\ufeff/, "")));
        status("已匯入設定檔「" + f.name + "」" + (w.length ? "；" + w.join("；") : ""), w.length > 0);
      } catch (e) { status("匯入設定檔失敗：" + e.message, true); }
    };
    rd.readAsText(f, "utf-8");
  };
  $("btn-ports-out").onclick = function () {
    var p = parsePorts();
    if (!p.list.length) { status("目標清單是空的", true); return; }
    var q = function (x) { x = String(x); return /[",\r\n]/.test(x) ? '"' + x.replace(/"/g, '""') + '"' : x; };
    var lines = ["name,lat,lon"].concat(p.list.map(function (x) { return [q(x.name), x.lat, x.lon].join(","); }));
    download(new Blob(["\ufeff" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" }), "目標清單_" + stamp() + ".csv");
  };

  // ── 雲量來源 ───────────────────────────────────────────────────────────────
  function srcNote() {
    var s = (cfg.wx_sources || []).filter(function (x) { return x.key === $("p-src").value; })[0];
    var om = (cfg.wx_sources || []).filter(function (x) { return x.key === "om"; })[0];
    $("src-note").textContent = s && s.key !== "met" && om && om.note ? "⚠ " + om.note : "";
    try { localStorage.setItem("atrdc_tasking_src", $("p-src").value); } catch (e) {}
  }
  $("p-src").onchange = function () { srcNote(); res = null; cmp = null; };

  // ── 訂單管理帶入 ─────────────────────────────────────────────────────────────
  function takeOrders() {
    var raw = null;
    try { raw = JSON.parse(localStorage.getItem(ORDERS_IN) || "null"); localStorage.removeItem(ORDERS_IN); } catch (e) { raw = null; }
    if (!raw || !Array.isArray(raw.orders) || !raw.orders.length) return false;
    var list = raw.orders.slice(0, MAX_PORTS);
    orderMap = {};
    $("ports").value = portsText(list.map(function (o) {
      var nm = (o.id + " " + (o.name || "")).replace(/[,，\t\r\n]+/g, " ").trim();
      orderMap[nm] = o.id;
      return { name: nm, lat: +o.lat, lon: +o.lon };
    }));
    try { sessionStorage.setItem("atrdc_tasking_ordermap", JSON.stringify(orderMap)); } catch (e) {}
    status("已從訂單管理帶入 " + list.length + " 筆訂單" + (raw.orders.length > MAX_PORTS ? "（超過 " + MAX_PORTS + " 筆，只取前 " + MAX_PORTS + " 筆）" : "") + "。");
    return true;
  }
  function ordersBar() {
    if (!orderMap) { try { orderMap = JSON.parse(sessionStorage.getItem("atrdc_tasking_ordermap") || "null"); } catch (e) { orderMap = null; } }
    var n = orderMap ? Object.keys(orderMap).length : 0;
    $("orders-bar").style.display = n ? "" : "none";
    $("orders-bar").innerHTML = n ? "📋 目前目標來自 " + n + " 筆訂單。模擬完成後可 <button id=\"btn-wb\"" + (res ? "" : " disabled") +
      ">回寫排程結果到訂單</button> <a href=\"/orders\" style=\"color:#79c0ff\">開啟訂單管理</a>" : "";
    var b = $("btn-wb"); if (b) b.onclick = writeBack;
  }
  function writeBack() {
    if (!res || !orderMap) return;
    var ports = res.ports || [], items = [];
    (res.schedule || []).forEach(function (c) {
      var p = ports[c.port]; var id = p && orderMap[p.name];
      if (id) items.push({ id: id, sat_label: c.sat_label, norad_id: c.norad_id, t: c.t, cloud: c.cloud, off_nadir: c.off_nadir, gsd_m: c.gsd_m, conf: c.conf });
    });
    var miss = Object.keys(orderMap).filter(function (nm) { return !items.some(function (x) { return x.id === orderMap[nm]; }); }).map(function (nm) { return orderMap[nm]; });
    post("/api/orders/schedule", { items: items, unscheduled: miss, cloud_src: res.cloud && res.cloud.src })
      .then(function (j) { status("已回寫：排入 " + j.scheduled + " 筆、未排入 " + j.unscheduled + " 筆" + (j.skipped ? "、略過 " + j.skipped + " 筆（訂單已完成／取消或不存在）" : "") + "。"); })
      .catch(function (e) { status("回寫失敗：" + e.message, true); });
  }

  // ── Cesium ─────────────────────────────────────────────────────────────────
  Cesium.Ion.defaultAccessToken = "";
  var viewer = new Cesium.Viewer("cesium", {
    baseLayer: new Cesium.ImageryLayer(new Cesium.SingleTileImageryProvider({
      url: "/api/globe_texture/default", rectangle: Cesium.Rectangle.fromDegrees(-180, -90, 180, 90),
    })),
    terrainProvider: new Cesium.EllipsoidTerrainProvider(),
    baseLayerPicker: false, geocoder: false, homeButton: false, sceneModePicker: true,
    navigationHelpButton: false, animation: false, timeline: false, infoBox: true, selectionIndicator: true,
    fullscreenButton: false, sceneMode: Cesium.SceneMode.SCENE2D,
    contextOptions: { webgl: { preserveDrawingBuffer: true } },     // 報表擷取地圖畫面用
  });
  viewer.cesiumWidget.creditContainer.style.display = "none";
  window.ATRDC_VIEWER = viewer;   // 視角控制（viewctl.js）
  var ds = new Cesium.CustomDataSource("tasking");
  viewer.dataSources.add(ds);
  function home() { viewer.camera.setView({ destination: Cesium.Rectangle.fromDegrees(104, 16, 132, 43) }); }
  home();
  viewer.selectedEntityChanged.addEventListener(function (e) {
    if (e && e.properties && e.properties.port) { selPort = e.properties.port.getValue(); renderTab(); }
  });

  function drawPorts(list) {
    if (res) return;               // 有結果時由 drawResult 負責
    ds.entities.removeAll();
    list.forEach(function (p) {
      ds.entities.add({ name: p.name, position: Cesium.Cartesian3.fromDegrees(p.lon, p.lat),
        point: { pixelSize: 7, color: Cesium.Color.fromCssColorString("#79c0ff"), outlineColor: Cesium.Color.BLACK, outlineWidth: 1 },
        label: { text: p.name, font: "11px sans-serif", pixelOffset: new Cesium.Cartesian2(8, 0), horizontalOrigin: Cesium.HorizontalOrigin.LEFT,
          fillColor: Cesium.Color.WHITE, showBackground: true, backgroundColor: Cesium.Color.fromAlpha(Cesium.Color.BLACK, 0.55),
          distanceDisplayCondition: new Cesium.DistanceDisplayCondition(0, 6.0e6) } });
    });
  }
  function drawResult() {
    ds.entities.removeAll();
    var byIdx = {};
    res.candidates.forEach(function (c) { byIdx[c.i] = c; });
    res.ports.forEach(function (p) {
      var col = Cesium.Color.fromCssColorString(COL[p.status] || "#79c0ff");
      var c = p.chosen != null ? byIdx[p.chosen] : null;
      var desc = "<b>" + esc(p.name) + "</b><br>" + esc(ST_TXT[p.status] || p.status) + "：" + esc(p.reason) +
        "<br>符合角度過頂 " + p.n_pass + " 次，白天 " + p.n_day + " 次，可拍 " + p.n_ok + " 次";
      if (c) desc += "<br>離天底角 " + c.off_nadir + "°、雲量 " + (c.cloud == null ? "—" : c.cloud + "%") + "、估算 GSD " + c.gsd_m + " m";
      ds.entities.add({ name: p.name, description: desc, properties: { port: p.i }, position: Cesium.Cartesian3.fromDegrees(p.lon, p.lat),
        point: { pixelSize: p.i === selPort ? 12 : 8, color: col, outlineColor: p.i === selPort ? Cesium.Color.WHITE : Cesium.Color.BLACK, outlineWidth: p.i === selPort ? 2 : 1 },
        label: { text: (c ? "#" + seqOf(c.i) + " " : "") + p.name, font: "11px sans-serif", pixelOffset: new Cesium.Cartesian2(8, 0),
          horizontalOrigin: Cesium.HorizontalOrigin.LEFT, fillColor: col, showBackground: true,
          backgroundColor: Cesium.Color.fromAlpha(Cesium.Color.BLACK, 0.6), distanceDisplayCondition: new Cesium.DistanceDisplayCondition(0, 6.0e6) } });
      if (c) {
        var sc = Cesium.Color.fromCssColorString(SAT_COLORS[c.sat % SAT_COLORS.length]);
        ds.entities.add({ name: c.sat_label + " → " + p.name, description: desc, properties: { port: p.i },
          polyline: { positions: Cesium.Cartesian3.fromDegreesArray([p.lon, p.lat, c.sub_lon, c.sub_lat]), width: 2, material: sc.withAlpha(0.9) } });
        ds.entities.add({ name: c.sat_label + " 星下點 " + c.t_local, description: desc, properties: { port: p.i },
          position: Cesium.Cartesian3.fromDegrees(c.sub_lon, c.sub_lat),
          point: { pixelSize: 5, color: sc, outlineColor: Cesium.Color.BLACK, outlineWidth: 1 } });
      }
    });
  }
  function seqOf(i) { for (var k = 0; k < res.schedule.length; k++) if (res.schedule[k].i === i) return res.schedule[k].seq; return ""; }
  function flyPort(j) {
    var p = res.ports[j]; if (!p) return;
    selPort = j;
    viewer.camera.flyTo({ destination: Cesium.Rectangle.fromDegrees(p.lon - 3, p.lat - 2.2, p.lon + 3, p.lat + 2.2), duration: 0.8 });
    drawResult(); renderTab();
  }

  // ── 結果 ───────────────────────────────────────────────────────────────────
  function tierTag(t) { return '<span class="tier">' + t + "</span>"; }
  function cloudTxt(c) { return c == null ? "—" : c.toFixed(0) + "%"; }
  function confTag(c) { return '<span class="tag c-' + c.conf + '" title="雲量預報時效 ' + c.lead_h.toFixed(0) + ' 小時">' + CONF_TXT[c.conf] + "</span>"; }
  function renderKpi() {
    var s = res.summary, w = res.window;
    var used = res.sats.map(function (x) { return x.used.reduce(function (a, d) { return a + d.length; }, 0); });
    var nSat = used.filter(function (n) { return n > 0; }).length;
    var cl = res.cloud;
    $("kpi").innerHTML =
      "<div><b>" + s.covered + " / " + s.ports + "</b><span>排入的目標</span></div>" +
      "<div><b>" + s.feasible_ports + "</b><span>至少有 1 次可拍的目標</span></div>" +
      "<div><b>" + s.covered + " / " + s.usable_slots + " / " + s.slots + '</b><span title="有可拍機會的名額：該衛星當天至少有一次通過全部條件的拍攝機會">使用／有可拍機會／全部名額</span></div>' +
      "<div><b>" + nSat + "</b><span>用到的衛星</span></div>" +
      "<div><b>" + s.tier_sum + "</b><span>價格等級總和</span></div>" +
      "<div><b>" + s.ok_candidates + " / " + s.candidates + "</b><span>可拍／符合角度的機會</span></div>" +
      '<div title="' + esc(cl.conf_rule) + '"><b>' + s.conf.high + " / " + s.conf.mid + " / " + (s.conf.low ? '<span class="warn">' + s.conf.low + "</span>" : "0") + "</b><span>預報可信度 高／中／低</span></div>" +
      '<div style="flex:1;min-width:220px"><span>期間 ' + w.dates[0] + " ～ " + w.dates[w.dates.length - 1] + "（台灣時間，" + w.days + " 天）<br>雲量：" +
      esc(cl.source) + (cl.updated_at ? "，更新 " + esc(cl.updated_at.replace("T", " ").slice(0, 16)) + " UTC" : "") +
      (cl.stale ? '，<span class="warn">連線失敗，使用上次下載的預報</span>' : "") +
      (cl.missing_ports ? '，<span class="warn">' + cl.missing_ports + " 個目標無預報</span>" : "") + "</span></div>";
  }
  function renderTab() {
    if (!res) return;
    document.querySelectorAll("#tabs button").forEach(function (b) { b.classList.toggle("on", b.dataset.t === tab); });
    var h = "";
    if (tab === "sched") {
      if (!res.schedule.length) { $("tab-body").innerHTML = '<div class="hint">沒有可排入的拍攝。請看「各目標狀態」的原因，或放寬條件。</div>'; return; }
      h = "<table><thead><tr><th>#</th><th>拍攝時刻（台灣）</th><th>衛星</th><th>等級</th><th>目標</th><th class='num'>離天底角</th><th class='num'>仰角</th>" +
        "<th class='num'>雲量</th><th>可信度</th><th class='num'>估算 GSD</th><th class='num'>太陽仰角</th><th class='num'>高度</th></tr></thead><tbody>";
      res.schedule.forEach(function (c) {
        h += '<tr class="ck' + (c.port === selPort ? " sel" : "") + '" data-p="' + c.port + '"><td>' + c.seq + "</td><td>" + c.t_local + "</td><td>" +
          '<span style="color:' + SAT_COLORS[c.sat % SAT_COLORS.length] + '">●</span> ' + esc(c.sat_label) + "</td><td>" + tierTag(c.tier) + "</td><td>" + esc(c.port_name) +
          "</td><td class='num'>" + c.off_nadir.toFixed(1) + "°</td><td class='num'>" + c.el.toFixed(1) + "°</td><td class='num'>" + cloudTxt(c.cloud) +
          "</td><td>" + confTag(c) + "</td><td class='num'>" + c.gsd_m.toFixed(2) + " m</td><td class='num'>" + c.sun_el.toFixed(0) + "°</td><td class='num'>" + c.alt_km.toFixed(0) + " km</td></tr>";
      });
      h += "</tbody></table>";
      if (res.summary.conf.low) h += '<div class="hint warn">有 ' + res.summary.conf.low + " 張排在預報時效超過 96 小時的時段，雲量預報可信度低；建議在拍攝前一天重新模擬。</div>";
    } else if (tab === "cmp") {
      h = cmpHtml();
    } else if (tab === "slots") {
      var byI = {};
      res.candidates.forEach(function (c) { byI[c.i] = c; });
      h = "<table><thead><tr><th>衛星</th><th>等級</th><th class='num'>可拍機會</th>" + res.window.dates.map(function (d) { return "<th>" + d.slice(5) + "</th>"; }).join("") + "</tr></thead><tbody>";
      res.sats.forEach(function (s) {
        h += "<tr><td>" + esc(s.label) + (s.in_index ? "" : ' <span class="hint">無 TLE</span>') + "</td><td>" + tierTag(s.tier) + "</td><td class='num'>" + s.n_ok + "</td>";
        s.used.forEach(function (list) {
          if (!list.length) { h += '<td class="slot empty">（未使用）</td>'; return; }
          h += '<td class="slot">' + list.map(function (i) { var c = byI[i]; return '<a href="#" data-p="' + c.port + '">#' + seqOf(i) + " " + esc(c.port_name) + "</a> " + c.t_local.slice(6, 11); }).join("<br>") + "</td>";
        });
        h += "</tr>";
      });
      h += "</tbody></table><div class='hint'>每格為該衛星當天（台灣時間）的拍攝名額；最多 " + res.params.per_day + " 張。</div>";
    } else if (tab === "ports") {
      var order = { scheduled: 0, conflict: 1, cloudy: 2, no_cloud: 3, night: 4, no_pass: 5 };
      var rows = res.ports.slice().sort(function (a, b) { return (order[a.status] - order[b.status]) || a.i - b.i; });
      h = "<table><thead><tr><th>目標</th><th>狀態</th><th class='num'>符合角度</th><th class='num'>白天</th><th class='num'>可拍</th><th>說明</th></tr></thead><tbody>";
      rows.forEach(function (p) {
        h += '<tr class="ck' + (p.i === selPort ? " sel" : "") + '" data-p="' + p.i + '"><td>' + esc(p.name) + '</td><td><span class="tag t-' + p.status + '">' + esc(ST_TXT[p.status]) +
          "</span></td><td class='num'>" + p.n_pass + "</td><td class='num'>" + p.n_day + "</td><td class='num'>" + p.n_ok + "</td><td style='white-space:normal'>" + esc(p.reason) + "</td></tr>";
      });
      h += "</tbody></table>";
    } else {
      var list = res.candidates.filter(function (c) { return selPort < 0 || c.port === selPort; });
      h = '<div class="hint">' + (selPort >= 0 ? "只列「" + esc(res.ports[selPort].name) + "」的機會。<a href='#' id='all-c'>顯示全部</a>" : "點地圖或表格中的目標可只看該目標。") + "</div>" +
        "<table><thead><tr><th>時刻（台灣）</th><th>衛星</th><th>等級</th><th>目標</th><th class='num'>離天底角</th><th class='num'>雲量</th><th>可信度</th><th class='num'>太陽仰角</th><th class='num'>GSD</th><th>判定</th></tr></thead><tbody>";
      list.forEach(function (c) {
        h += '<tr class="ck' + (c.port === selPort ? " sel" : "") + '" data-p="' + c.port + '"><td>' + c.t_local + "</td><td>" + esc(c.sat_label) + "</td><td>" + tierTag(c.tier) + "</td><td>" + esc(c.port_name) +
          "</td><td class='num'>" + c.off_nadir.toFixed(1) + "°</td><td class='num'>" + cloudTxt(c.cloud) + "</td><td>" + confTag(c) + "</td><td class='num'>" + c.sun_el.toFixed(0) + "°</td><td class='num'>" + c.gsd_m.toFixed(2) +
          '</td><td><span class="tag t-' + c.status + '">' + esc(OPP_TXT[c.status]) + "</span>" + (c.chosen ? " ✔ 排入" : "") + "</td></tr>";
      });
      h += "</tbody></table>";
    }
    $("tab-body").innerHTML = h;
    var all = $("all-c");
    if (all) all.onclick = function (e) { e.preventDefault(); selPort = -1; drawResult(); renderTab(); };
  }
  $("tab-body").addEventListener("click", function (e) {
    var el = e.target.closest("[data-p]");
    if (!el) return;
    e.preventDefault();
    flyPort(+el.dataset.p);
  });
  $("tabs").addEventListener("click", function (e) {
    var b = e.target.closest("button"); if (!b) return;
    tab = b.dataset.t; renderTab();
  });

  // ── 執行 ───────────────────────────────────────────────────────────────────
  function reqBody() {
    var p = parsePorts();
    if (p.bad.length) { status("目標清單第 " + p.bad.join("、") + " 行格式錯誤（名稱,緯度,經度）", true); return null; }
    if (!p.list.length) { status("目標清單是空的", true); return null; }
    if (p.list.length > MAX_PORTS) { status("目標最多 " + MAX_PORTS + " 個（目前 " + p.list.length + " 個）", true); return null; }
    return {
      start: $("p-start").value, days: +$("p-days").value, per_day: +$("p-perday").value,
      max_cloud: +$("p-cloud").value, max_off_nadir: +$("p-off").value, min_sun_el: +$("p-sun").value,
      allow_missing_cloud: $("p-allow").checked, ports: p.list, sats: satReq(), custom_sats: customReq(), cloud_src: $("p-src").value,
    };
  }
  function post(url, body) {
    return fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })
      .then(function (r) { return r.json().then(function (j) { if (!r.ok) throw new Error(j.error || r.status); return j; }); });
  }
  function run() {
    var body = reqBody();
    if (!body) return;
    $("btn-run").disabled = true;
    status("計算中：搜尋拍攝機會並下載各目標雲量預報（第一次約需 10～30 秒）…");
    var t0 = Date.now();
    post("/api/tasking/plan", body)
      .then(function (j) {
        res = j; cmp = null; selPort = -1;
        if (tab === "cmp") tab = "sched";
        renderKpi(); drawResult(); renderTab(); home(); ordersBar();
        $("btn-csv").disabled = !j.schedule.length;
        $("btn-rep").disabled = $("btn-print").disabled = $("btn-cmp").disabled = false;
        var msg = "完成（" + ((Date.now() - t0) / 1000).toFixed(1) + " 秒）：排入 " + j.summary.covered + " / " + j.summary.ports + " 個目標。";
        if (j.cloud.error && j.cloud.missing_ports) { status(msg + "\n雲量預報：" + j.cloud.error, true); return; }
        status(msg);
      })
      .catch(function (e) { status("失敗：" + e.message, true); })
      .then(function () { $("btn-run").disabled = false; });
  }
  // ── 方案比較 ───────────────────────────────────────────────────────────────
  function compare() {
    var body = reqBody();
    if (!body || !res) return;
    $("btn-cmp").disabled = true;
    status("比較方案中：以最寬條件搜尋一次拍攝機會，再依各方案重新指派…");
    var t0 = Date.now();
    post("/api/tasking/compare", body)
      .then(function (j) {
        cmp = j; tab = "cmp"; renderTab();
        status("方案比較完成（" + ((Date.now() - t0) / 1000).toFixed(1) + " 秒），見「方案比較」分頁。");
      })
      .catch(function (e) { status("方案比較失敗：" + e.message, true); })
      .then(function () { $("btn-cmp").disabled = false; });
  }
  function signed(n) { return n > 0 ? "+" + n : String(n); }
  function cmpRows() {
    return cmp.variants.map(function (v) {
      return { label: v.label, covered: v.covered + " / " + cmp.ports, delta: v.key === "base" ? "—" : signed(v.delta),
        tier: v.tier_sum + (v.key === "base" ? "" : "（" + signed(v.tier_delta) + "）"), avg: v.tier_avg.toFixed(2),
        low: v.low_conf, added: v.added.join("、") || "—", v: v };
    });
  }
  function cmpHtml() {
    if (!cmp) return '<div class="hint">按側欄「比較放寬方案」，可看放寬每天張數、雲量、離天底角或多排 1 天各能多拍幾個目標。</div>';
    var h = "<table><thead><tr><th>方案</th><th class='num'>排入目標</th><th class='num'>比目前多</th><th class='num'>價格等級總和</th><th class='num'>平均等級</th><th class='num'>低可信度張數</th><th>新增目標</th></tr></thead><tbody>";
    cmpRows().forEach(function (r) {
      var good = r.v.key !== "base" && r.v.delta > 0;
      h += "<tr" + (r.v.key === "base" ? ' style="font-weight:700"' : "") + "><td>" + esc(r.label) + "</td><td class='num'>" + r.covered + "</td><td class='num'" + (good ? ' style="color:var(--ok)"' : "") + ">" + r.delta +
        "</td><td class='num'>" + r.tier + "</td><td class='num'>" + r.avg + "</td><td class='num'" + (r.low ? ' style="color:var(--warn)"' : "") + ">" + r.low +
        "</td><td style='white-space:normal'>" + esc(r.added) + "</td></tr>";
    });
    return h + "</tbody></table><div class='hint'>每列只放寬一個條件，其他條件與目前相同。價格等級總和越高代表用到越多、越貴的衛星；平均等級是每張影像的平均價格等級。" +
      "低可信度張數＝排在預報時效超過 96 小時的拍攝。" + (cmp.cloud.missing_ports ? ' <span class="warn">' + cmp.cloud.missing_ports + " 個目標無雲量預報。</span>" : "") + "</div>";
  }

  // 台灣時間完整日期時刻（YYYY-MM-DD HH:MM:SS；跨年也正確）
  function twFull(iso) { return new Date(Date.parse(iso) + 8 * 3600000).toISOString().slice(0, 19).replace("T", " "); }
  function download(blob, name) {
    var a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = name;
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(function () { URL.revokeObjectURL(a.href); }, 2000);
  }
  function csv() {
    if (!res) return;
    var q = function (s) { s = String(s == null ? "" : s); return /[",\n]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; };
    var lines = ["順序,拍攝時刻（台灣）,拍攝時刻 UTC,衛星,NORAD,價格等級,目標,目標緯度,目標經度,離天底角(°),仰角(°),方位(°),雲量(%),預報時效(小時),預報可信度,估算GSD(m),太陽仰角(°),衛星高度(km)"];
    res.schedule.forEach(function (c) {
      var p = res.ports[c.port];
      lines.push([c.seq, twFull(c.t), c.t, c.sat_label, c.norad_id, c.tier, p.name, p.lat, p.lon,
        c.off_nadir, c.el, c.az, c.cloud == null ? "" : c.cloud, c.lead_h, CONF_TXT[c.conf], c.gsd_m, c.sun_el, c.alt_km].map(q).join(","));
    });
    lines.push("");
    lines.push("未排入目標,狀態,原因");
    res.ports.filter(function (p) { return p.status !== "scheduled"; }).forEach(function (p) { lines.push([p.name, ST_TXT[p.status], p.reason].map(q).join(",")); });
    download(new Blob(["\ufeff" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" }),
      "tasking_" + res.window.start_date + "_" + res.window.days + "d.csv");
  }

  // ── 偵照建議報表（獨立 HTML，可列印／存成 PDF）────────────────────────────────
  function mapImage() {
    try { if (viewer.selectedEntity) viewer.selectedEntity = undefined; home(); viewer.render(); var u = viewer.scene.canvas.toDataURL("image/jpeg", 0.85); return u.length > 2000 ? u : null; }
    catch (e) { return null; }
  }
  function bottleneck() {
    var s = res.summary;
    var miss = res.ports.filter(function (p) { return p.status !== "scheduled"; });
    if (!miss.length) return "全部 " + s.ports + " 個目標都已排入。";
    var cnt = {};
    miss.forEach(function (p) { cnt[p.status] = (cnt[p.status] || 0) + 1; });
    var parts = Object.keys(cnt).map(function (k) { return ST_TXT[k] + " " + cnt[k] + " 個"; });
    var txt = "未排入 " + miss.length + " 個目標（" + parts.join("、") + "）。";
    if (cnt.conflict) {
      txt += "全部 " + s.slots + " 個名額中，只有 " + s.usable_slots + " 個當天有通過所有條件的拍攝機會，" +
        "其餘名額的過頂不是在夜間就是雲量過高；在這些條件下最多只能排入 " + s.covered + " 個目標。" +
        "若要提高覆蓋，可放寬每顆每天的張數、延長天數，或放寬雲量／離天底角門檻。";
    }
    return txt;
  }
  function reportHtml(about) {
    var s = res.summary, w = res.window, pr = res.params, cl = res.cloud;
    var byI = {};
    res.candidates.forEach(function (c) { byI[c.i] = c; });
    var gen = twFull(new Date().toISOString());
    var tb = function (head, rows) {
      return "<table><thead><tr>" + head.map(function (h) { return "<th>" + h + "</th>"; }).join("") + "</tr></thead><tbody>" +
        rows.map(function (r) { return "<tr>" + r.map(function (x) { return "<td>" + x + "</td>"; }).join("") + "</tr>"; }).join("") + "</tbody></table>";
    };
    var NUM = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十"], sec = 0;
    var H2 = function (t) { return "<h2>" + NUM[sec++] + "、" + t + "</h2>"; };
    var h = [];
    h.push("<!DOCTYPE html><html lang=\"zh-TW\"><head><meta charset=\"utf-8\"><title>偵照建議報表 " + esc(w.dates[0]) + "</title><style>" +
      "body{font:13px 'Microsoft JhengHei','Noto Sans TC',sans-serif;color:#111;margin:24px auto;max-width:1050px;padding:0 16px}" +
      "h1{font-size:22px;margin:0 0 4px}h2{font-size:16px;margin:22px 0 8px;border-left:4px solid #1f6feb;padding-left:8px}" +
      ".meta{color:#555;font-size:12px}table{border-collapse:collapse;width:100%;margin:4px 0 8px;font-size:12px}" +
      "th,td{border:1px solid #ccc;padding:4px 6px;text-align:left}th{background:#f0f3f6}" +
      ".kpi{display:flex;gap:10px;flex-wrap:wrap}.kpi div{border:1px solid #ccc;border-radius:6px;padding:6px 12px}.kpi b{display:block;font-size:18px}" +
      ".note{background:#fff8e1;border:1px solid #f2c94c;border-radius:6px;padding:8px 12px}img{max-width:100%;border:1px solid #ccc}" +
      "ul{margin:4px 0;padding-left:20px}@media print{body{margin:0;max-width:none}h2{break-after:avoid}tr{break-inside:avoid}}</style></head><body>");
    h.push("<h1>偵照建議報表 — Vantor 光學衛星多目標拍攝排程</h1>");
    h.push("<div class=\"meta\">產製時間：" + gen + "（台灣時間）　軟體：" + esc(about.app || "SatDashboard") + " v" + esc(about.version || "") +
      "　期間：" + w.dates[0] + " ～ " + w.dates[w.dates.length - 1] + "（台灣時間，" + w.days + " 天）</div>");

    h.push(H2("結論") + "<div class=\"kpi\">" +
      "<div><b>" + s.covered + " / " + s.ports + "</b>排入的目標</div>" +
      "<div><b>" + s.covered + " / " + s.usable_slots + " / " + s.slots + "</b>使用／有可拍機會／全部名額</div>" +
      "<div><b>" + s.tier_sum + "</b>價格等級總和</div>" +
      "<div><b>" + s.ok_candidates + " / " + s.candidates + "</b>可拍／符合角度的機會</div>" +
      "<div><b>" + s.conf.high + " / " + s.conf.mid + " / " + s.conf.low + "</b>預報可信度 高／中／低</div></div>");
    var use = res.sats.map(function (x) { return { l: x.label, t: x.tier, n: x.used.reduce(function (a, d) { return a + d.length; }, 0) }; })
      .filter(function (x) { return x.n > 0; }).sort(function (a, b) { return a.t - b.t; });   // res.sats 已依等級排序；保險再排一次
    h.push("<p>" + esc(bottleneck()) + "</p><p>建議使用衛星（依價格等級）：" +
      (use.length ? use.map(function (x) { return esc(x.l) + "（等級 " + x.t + "）" + x.n + " 張"; }).join("、") : "無") + "。</p>");
    if (s.conf.low) h.push("<p class=\"note\">本排程有 " + s.conf.low + " 張排在預報時效超過 96 小時的時段，雲量預報可信度低；建議在拍攝前一天重新模擬並確認雲量。</p>");
    var best = cmp ? cmp.variants.filter(function (v) { return v.key !== "base" && v.delta > 0; }).sort(function (a, b) { return b.delta - a.delta || a.tier_delta - b.tier_delta; })[0] : null;
    if (best) h.push("<p>放寬條件中效果最大的是「" + esc(best.label) + "」，可再多排入 " + best.delta + " 個目標（價格等級總和 " + signed(best.tier_delta) + "），詳見「放寬方案比較」。</p>");

    h.push(H2("排程條件") + "<ul>" +
      "<li>每顆衛星每天（台灣時間日曆日）最多拍 " + pr.per_day + " 張；每個目標拍到 1 張即完成。</li>" +
      "<li>拍攝時刻目標的離天底角 ≤ " + pr.max_off_nadir + "°、太陽仰角 ≥ " + pr.min_sun_el + "°、雲量預報 &lt; " + pr.max_cloud + "%" +
      (pr.allow_missing_cloud ? "（雲量缺資料時視為可拍）" : "（雲量缺資料時不可拍）") + "。</li>" +
      "<li>指派方式：最小成本最大流，先讓拍到的目標最多，再讓價格等級總和最低（解析度較低的衛星優先），同等級取離天底角小、雲量低者。</li>" +
      "<li>雲量來源：" + esc(cl.source) + (cl.updated_at ? "，預報更新 " + esc(cl.updated_at.replace("T", " ").slice(0, 16)) + " UTC" : "") +
      (cl.stale ? "（連線失敗，使用上次下載的預報）" : "") + (cl.missing_ports ? "；" + cl.missing_ports + " 個目標無預報" : "") + "。</li>" +
      "<li>雲量預報可信度：" + esc(cl.conf_rule) + "（以模擬當下 " + twFull(w.now) + " 起算）。</li></ul>");
    h.push(tb(["衛星", "NORAD", "天底全色 GSD", "價格等級", "可拍機會", "排入張數"], res.sats.map(function (x) {
      var n = x.used.reduce(function (a, d) { return a + d.length; }, 0);
      return [esc(x.label) + (x.in_index ? "" : "（無 TLE）"), x.norad_id, x.gsd_m.toFixed(2) + " m", x.tier, x.n_ok, n];
    })));

    var img = mapImage();
    if (img) h.push(H2("目標狀態圖") + "<img src=\"" + img + "\" alt=\"目標狀態圖\"><div class=\"meta\">綠：已排入　橘：可拍但名額不足　灰：雲量過高／無預報　紅：無符合角度的白天過頂；線段為目標 → 拍攝時刻的星下點，數字為拍攝順序。</div>");

    h.push(H2("建議拍攝順序"));
    h.push(res.schedule.length ? tb(["#", "拍攝時刻（台灣）", "衛星", "等級", "目標", "目標座標", "離天底角", "仰角", "雲量", "預報可信度", "估算 GSD", "太陽仰角"],
      res.schedule.map(function (c) {
        var p = res.ports[c.port];
        return [c.seq, twFull(c.t), esc(c.sat_label), c.tier, esc(p.name), p.lat.toFixed(3) + ", " + p.lon.toFixed(3),
          c.off_nadir.toFixed(1) + "°", c.el.toFixed(1) + "°", cloudTxt(c.cloud), CONF_TXT[c.conf] + "（" + c.lead_h.toFixed(0) + " h）", c.gsd_m.toFixed(2) + " m", c.sun_el.toFixed(0) + "°"];
      })) : "<p>沒有可排入的拍攝。</p>");

    h.push(H2("衛星名額表"));
    h.push(tb(["衛星", "等級"].concat(w.dates), res.sats.map(function (x) {
      return [esc(x.label), x.tier].concat(x.used.map(function (list) {
        return list.length ? list.map(function (i) { var c = byI[i]; return "#" + seqOf(i) + " " + esc(c.port_name) + " " + twFull(c.t).slice(11, 16); }).join("<br>") : "—";
      }));
    })));

    var miss = res.ports.filter(function (p) { return p.status !== "scheduled"; });
    h.push(H2("未排入目標與原因"));
    h.push(miss.length ? tb(["目標", "狀態", "符合角度過頂", "白天", "可拍", "說明"], miss.map(function (p) {
      return [esc(p.name), esc(ST_TXT[p.status]), p.n_pass, p.n_day, p.n_ok, esc(p.reason)];
    })) : "<p>無。</p>");

    if (cmp) {
      h.push(H2("放寬方案比較"));
      h.push(tb(["方案", "排入目標", "比目前多", "價格等級總和", "平均等級", "低可信度張數", "新增目標"], cmpRows().map(function (r) {
        return [esc(r.label), r.covered, r.delta, r.tier, r.avg, r.low, esc(r.added)];
      })));
      h.push("<div class=\"meta\">每列只放寬一個條件，其他條件與目前相同；平均等級為每張影像的平均價格等級。</div>");
    }

    h.push(H2("限制與注意事項") + "<div class=\"note\"><ul>" +
      "<li>價格等級只依解析度排序，不是 Vantor 實際報價。</li>" +
      "<li>目標座標為港區代表點的近似座標；實際拍攝範圍需依影像幅寬另行規劃。</li>" +
      "<li>雲量為目標單點的總雲量預報（約 2.5 天內逐時、之後每 6 小時），預報時效超過 96 小時（可信度「低」）時準確度明顯下降；衛星位置以資料庫最新 TLE 外推，越遠誤差越大。</li>" +
      "<li>GSD 依斜距與入射角由天底規格估算；實際成像另受衛星排程優先序、姿態機動時間與其他客戶訂單影響，本報表僅供規劃參考。</li></ul></div>");
    h.push("</body></html>");
    return h.join("");
  }
  function withAbout(fn) {
    fetch("/api/about").then(function (r) { return r.json(); }).catch(function () { return {}; }).then(fn);
  }
  function reportDownload() {
    if (!res) return;
    withAbout(function (ab) {
      download(new Blob([reportHtml(ab)], { type: "text/html;charset=utf-8" }), "偵照建議報表_" + res.window.start_date + "_" + res.window.days + "d.html");
    });
  }
  function reportPrint() {
    if (!res) return;
    var wnd = window.open("", "_blank");
    if (!wnd) { status("瀏覽器擋住了新視窗，請允許彈出視窗或改用「下載報表」", true); return; }
    withAbout(function (ab) {
      wnd.document.open(); wnd.document.write(reportHtml(ab)); wnd.document.close();
      setTimeout(function () { wnd.focus(); wnd.print(); }, 400);
    });
  }
  window.TaskingReport = { html: function (ab) { return res ? reportHtml(ab || {}) : null; }, importText: importText };   // 測試用

  $("btn-run").onclick = run;
  $("btn-csv").onclick = csv;
  $("btn-rep").onclick = reportDownload;
  $("btn-print").onclick = reportPrint;
  $("btn-cmp").onclick = compare;
  $("btn-import").onclick = function () { $("file-import").click(); };
  $("file-import").onchange = function () { importFiles(this.files); this.value = ""; };
  ["dragover", "dragenter"].forEach(function (ev) {
    $("ports").addEventListener(ev, function (e) { e.preventDefault(); $("ports").classList.add("drop"); });
  });
  ["dragleave", "drop"].forEach(function (ev) {
    $("ports").addEventListener(ev, function () { $("ports").classList.remove("drop"); });
  });
  $("ports").addEventListener("drop", function (e) { e.preventDefault(); importFiles(e.dataTransfer && e.dataTransfer.files); });
  $("btn-reset").onclick = function () { $("ports").value = portsText(cfg.ports); res = null; cmp = null; updateCount(); };
  $("ports").addEventListener("input", function () { res = null; cmp = null; updateCount(); });

  fetch("/api/tasking/config").then(function (r) { return r.json(); }).then(function (c) {
    cfg = c;
    var d = c.defaults;
    $("p-start").value = d.start; $("p-days").value = d.days; $("p-perday").value = d.per_day;
    $("p-cloud").value = d.max_cloud; $("p-off").value = d.max_off_nadir; $("p-sun").value = d.min_sun_el;
    $("p-src").innerHTML = (c.wx_sources || []).map(function (x) { return '<option value="' + x.key + '">' + esc(x.label) + "</option>"; }).join("");
    var ls = null; try { ls = localStorage.getItem("atrdc_tasking_src"); } catch (e) {}
    $("p-src").value = ls && [].some.call($("p-src").options, function (o) { return o.value === ls; }) ? ls : d.cloud_src || "met";
    srcNote();
    $("ports").value = portsText(c.ports);
    renderSats();
    if (!takeOrders()) { try { sessionStorage.removeItem("atrdc_tasking_ordermap"); } catch (e) {} orderMap = null; }
    updateCount(); ordersBar(); drawPorts(parsePorts().list);
  }).catch(function (e) { status("載入設定失敗：" + e.message, true); });
})();
