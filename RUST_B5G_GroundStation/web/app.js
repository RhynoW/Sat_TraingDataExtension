"use strict";
// B5G／福衛地面站監控：前端（Cesium 1.114 3D、天空圖、設定、過頂預報）
// 衛星即時方位仰角在前端由 Cesium 取樣位置（ECEF）換算，過頂預報與指向表由後端計算。

const $ = (s) => document.querySelector(s);
const $$ = (s) => Array.from(document.querySelectorAll(s));
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
async function api(url, opt) {
  const r = await fetch(url, opt);
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error || `HTTP ${r.status}`);
  return j;
}
const jbody = (method, obj) => ({ method, headers: { "content-type": "application/json" }, body: JSON.stringify(obj) });
const D2R = Math.PI / 180, R2D = 180 / Math.PI, RE = 6371008.8, C_KM_S = 299792.458;
// 一階都卜勒：下行接收偏移 −ṙ/c·f；上行預補償 f·β/(1−β)（β=ṙ/c，ṙ>0 遠離）
const dopDown = (rate, fMHz) => -rate / C_KM_S * fMHz * 1e6;
const dopUp = (rate, fMHz) => { const b = rate / C_KM_S; return fMHz * 1e6 * b / (1 - b); };
const fmtHz = (hz) => Math.abs(hz) >= 1000 ? `${hz >= 0 ? "+" : "−"}${(Math.abs(hz) / 1000).toFixed(2)} kHz` : `${hz >= 0 ? "+" : "−"}${Math.abs(hz).toFixed(0)} Hz`;
function satFreq(norad) {
  const f = S?.sat_freqs?.[norad] || S?.sat_freqs?.[String(norad)];
  return f ? [f.down_mhz, f.up_mhz] : [S?.freq_mhz ?? 2200, S?.uplink_mhz ?? 2050];
}

let S = null;          // 設定
let H = null;          // /api/horizon 回應
let SATS = [];         // /api/sats
let PASSES = null;     // /api/passes
let selNorad = null, selPass = null, selTrack = null;
let viewer = null, stationPos = null, enuInv = null, pickMode = false;
const satEnts = new Map();
let orbitWin = null, orbitLoading = false;
const ent = {};

// ───────── 時間格式 ─────────
function tzOff() { return (S?.tz_hours ?? 8) * 3600e3; }
function fmtT(iso, withDate = true) {
  if (!iso) return "—";
  const d = new Date(new Date(iso).getTime() + tzOff());
  const p = (n) => String(n).padStart(2, "0");
  const t = `${p(d.getUTCHours())}:${p(d.getUTCMinutes())}:${p(d.getUTCSeconds())}`;
  return withDate ? `${p(d.getUTCMonth() + 1)}-${p(d.getUTCDate())} ${t}` : t;
}
const fmtDur = (s) => { s = Math.round(s); return s >= 60 ? `${Math.floor(s / 60)}m${String(s % 60).padStart(2, "0")}s` : `${s}s`; };
const tzLabel = () => { const h = S?.tz_hours ?? 8; return `UTC${h >= 0 ? "+" : ""}${h}`; };

// ───────── 分頁 ─────────
$$(".tabs button").forEach((b) => b.addEventListener("click", () => {
  $$(".tabs button").forEach((x) => x.classList.toggle("on", x === b));
  $$(".tab").forEach((t) => t.classList.toggle("on", t.id === "tab-" + b.dataset.tab));
  if (b.dataset.tab === "data") refreshData();
}));

// ───────── 側欄收合 ─────────
function setAside(collapsed) {
  document.body.classList.toggle("collapsed", collapsed);
  const b = $("#btnAside");
  b.textContent = collapsed ? "▶" : "◀";
  b.title = $("#btnMenu").title = (collapsed ? "展開" : "收起") + "側欄（快捷鍵 \\）";
  try { localStorage.setItem("b5g.asideCollapsed", collapsed ? "1" : "0"); } catch (e) {}
}
const toggleAside = () => setAside(!document.body.classList.contains("collapsed"));
$("#btnAside").addEventListener("click", toggleAside);
$("#btnMenu").addEventListener("click", toggleAside);
document.addEventListener("keydown", (e) => {
  if (e.key !== "\\" || e.ctrlKey || e.altKey || e.metaKey || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return;
  setAside(!document.body.classList.contains("collapsed"));
});
try { if (localStorage.getItem("b5g.asideCollapsed") === "1") setAside(true); } catch (e) {}

// ───────── Cesium ─────────
function initViewer() {
  Cesium.Ion.defaultAccessToken = "";
  viewer = new Cesium.Viewer("globe", {
    baseLayer: false, baseLayerPicker: false, geocoder: false, homeButton: false, sceneModePicker: true,
    navigationHelpButton: false, animation: true, timeline: true, fullscreenButton: false, infoBox: false,
    selectionIndicator: true, terrainProvider: new Cesium.EllipsoidTerrainProvider(), shouldAnimate: true,
  });
  viewer.scene.globe.enableLighting = true;
  viewer.scene.globe.depthTestAgainstTerrain = false;
  const now = Cesium.JulianDate.now();
  viewer.clock.startTime = Cesium.JulianDate.addHours(now, -1, new Cesium.JulianDate());
  viewer.clock.stopTime = Cesium.JulianDate.addDays(now, 3, new Cesium.JulianDate());
  viewer.clock.currentTime = now.clone();
  viewer.clock.clockRange = Cesium.ClockRange.UNBOUNDED;
  viewer.clock.multiplier = 1;
  viewer.timeline.zoomTo(viewer.clock.startTime, Cesium.JulianDate.addHours(now, 12, new Cesium.JulianDate()));
  setBase(localStorage.getItem("b5g_base") || "ne");
  $("#baseLayer").value = localStorage.getItem("b5g_base") || "ne";

  viewer.selectedEntityChanged.addEventListener((e) => {
    if (e && e.id && String(e.id).startsWith("sat-")) selectSat(Number(String(e.id).slice(4)), false);
  });
  const h = new Cesium.ScreenSpaceEventHandler(viewer.scene.canvas);
  h.setInputAction((click) => {
    if (!pickMode) return;
    const c = viewer.camera.pickEllipsoid(click.position, viewer.scene.globe.ellipsoid);
    if (!c) return;
    const g = Cesium.Cartographic.fromCartesian(c);
    const f = $("#fStn");
    f.lat.value = (g.latitude * R2D).toFixed(5);
    f.lon.value = (g.longitude * R2D).toFixed(5);
    f.ground_m.value = "";
    setPick(false);
    $("#stnMsg").textContent = "已選取位置，按「儲存並重算」套用";
  }, Cesium.ScreenSpaceEventType.LEFT_CLICK);

  ent.line = viewer.entities.add({
    id: "pointing",
    polyline: {
      positions: new Cesium.CallbackProperty((time) => {
        const e = selNorad && satEnts.get(selNorad);
        if (!e || !e._look || !e._look.visible || !stationPos) return [];
        const p = e.position.getValue(time);
        return p ? [stationPos, p] : [];
      }, false),
      width: 2, arcType: Cesium.ArcType.NONE, material: Cesium.Color.LIME,
    },
  });
  let last = 0;
  viewer.clock.onTick.addEventListener((clk) => {
    const t = performance.now();
    if (t - last < 250) return;
    last = t;
    tick(clk.currentTime);
  });
}

function setBase(v) {
  const L = viewer.imageryLayers;
  L.removeAll();
  L.add(Cesium.ImageryLayer.fromProviderAsync(Cesium.TileMapServiceImageryProvider.fromUrl(Cesium.buildModuleUrl("Assets/Textures/NaturalEarthII"))));
  if (v === "esri") {
    L.add(new Cesium.ImageryLayer(new Cesium.UrlTemplateImageryProvider({
      url: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}",
      credit: "Esri, Maxar, Earthstar Geographics", maximumLevel: 19,
    })));
  } else if (v === "osm") {
    L.add(new Cesium.ImageryLayer(new Cesium.UrlTemplateImageryProvider({
      url: "https://tile.openstreetmap.org/{z}/{x}/{y}.png", credit: "© OpenStreetMap contributors", maximumLevel: 19,
    })));
  }
  localStorage.setItem("b5g_base", v);
}
$("#baseLayer").addEventListener("change", (e) => setBase(e.target.value));
$("#btnHome").addEventListener("click", () => flyHome());
$("#btnNow").addEventListener("click", () => {
  viewer.clock.currentTime = Cesium.JulianDate.now();
  viewer.clock.multiplier = 1;
  viewer.clock.shouldAnimate = true;
});
$("#showFoot").addEventListener("change", drawStation);
$("#showFence").addEventListener("change", drawStation);

function flyHome() {
  if (!S) return;
  viewer.camera.flyTo({ destination: Cesium.Cartesian3.fromDegrees(S.station.lon, S.station.lat - 9, 2600e3), orientation: { heading: 0, pitch: -55 * D2R, roll: 0 }, duration: 1.2 });
}

function groundM() { return S.station.ground_m ?? H?.horizon?.ground_m ?? 0; }
function effAt(az) { const e = H?.eff; if (!e) return S?.min_el ?? 0; return e[((Math.round(az) % 360) + 360) % 360]; }

// 地面站、遮蔽牆、可見範圍
function drawStation() {
  if (!viewer || !S) return;
  const st = S.station;
  const gEll = groundM() + st.geoid_m;
  const aEll = gEll + st.mast_m;
  stationPos = Cesium.Cartesian3.fromDegrees(st.lon, st.lat, aEll);
  enuInv = Cesium.Matrix4.inverseTransformation(Cesium.Transforms.eastNorthUpToFixedFrame(stationPos), new Cesium.Matrix4());
  ["stn", "fence", "foot", "footGeo"].forEach((k) => { if (ent[k]) { viewer.entities.remove(ent[k]); ent[k] = null; } });
  ent.stn = viewer.entities.add({
    id: "station", position: stationPos,
    point: { pixelSize: 10, color: Cesium.Color.YELLOW, outlineColor: Cesium.Color.BLACK, outlineWidth: 2 },
    label: { text: st.name, font: "13px sans-serif", pixelOffset: new Cesium.Cartesian2(0, -18), fillColor: Cesium.Color.YELLOW, showBackground: true, backgroundColor: Cesium.Color.BLACK.withAlpha(0.5) },
  });
  if (H?.eff && $("#showFence").checked) {
    // 遮蔽牆：半徑 5 km，牆頂＝從天線看出去的有效遮蔽仰角（不誇大）
    const R = 5000, pos = [], top = [], bot = [];
    for (let az = 0; az <= 360; az += 2) {
      const [la, lo] = dest(st.lat, st.lon, az, R);
      pos.push(Cesium.Cartesian3.fromDegrees(lo, la, 0));
      bot.push(gEll);
      top.push(aEll + R * Math.tan(Math.max(effAt(az), 0) * D2R));
    }
    ent.fence = viewer.entities.add({ id: "fence", wall: { positions: pos, minimumHeights: bot, maximumHeights: top, material: Cesium.Color.ORANGE.withAlpha(0.35), outline: true, outlineColor: Cesium.Color.ORANGE } });
  }
  if (H?.eff && $("#showFoot").checked) {
    const e = selNorad && satEnts.get(selNorad);
    const hKm = (e && e._alt) || 550;
    const ring = (fn) => {
      const p = [];
      for (let az = 0; az <= 360; az += 1) {
        const eps = fn(az % 360) * D2R;
        const lam = Math.acos(RE * Math.cos(eps) / (RE + hKm * 1000)) - eps;
        const [la, lo] = dest(st.lat, st.lon, az, lam * RE);
        p.push(Cesium.Cartesian3.fromDegrees(lo, la, 0));
      }
      return p;
    };
    ent.foot = viewer.entities.add({ id: "foot", name: `可見範圍（${Math.round(hKm)} km）`, polyline: { positions: ring(effAt), width: 2, material: Cesium.Color.CYAN } });
    ent.footGeo = viewer.entities.add({ id: "footGeo", polyline: { positions: ring(() => 0), width: 1, material: new Cesium.PolylineDashMaterialProperty({ color: Cesium.Color.GRAY }) } });
  }
}

function dest(lat, lon, az, d) {
  const p1 = lat * D2R, l1 = lon * D2R, dr = d / RE, th = az * D2R;
  const p2 = Math.asin(Math.sin(p1) * Math.cos(dr) + Math.cos(p1) * Math.sin(dr) * Math.cos(th));
  const l2 = l1 + Math.atan2(Math.sin(th) * Math.sin(dr) * Math.cos(p1), Math.cos(dr) - Math.sin(p1) * Math.sin(p2));
  return [p2 * R2D, l2 * R2D];
}

const COLORS = ["#58a6ff", "#f778ba", "#a5d6ff", "#ffa657", "#d2a8ff", "#7ee787", "#ff7b72", "#79c0ff", "#e3b341", "#56d4dd"];
function satColor(prio) { return Cesium.Color.fromCssColorString(COLORS[prio % COLORS.length]); }

async function loadOrbits(center) {
  if (orbitLoading || !viewer) return;
  orbitLoading = true;
  try {
    const c = center || viewer.clock.currentTime;
    const start = Cesium.JulianDate.addMinutes(c, -60, new Cesium.JulianDate());
    const hours = 14, step = 30;
    const j = await api(`/api/orbits?start=${encodeURIComponent(Cesium.JulianDate.toIso8601(start, 0))}&hours=${hours}&step=${step}`);
    const t0 = Cesium.JulianDate.fromIso8601(j.start);
    const keep = new Set();
    for (const s of j.sats) {
      keep.add(s.norad);
      const prop = new Cesium.SampledPositionProperty(Cesium.ReferenceFrame.FIXED);
      prop.setInterpolationOptions({ interpolationDegree: 5, interpolationAlgorithm: Cesium.LagrangePolynomialApproximation });
      const times = [], vals = [];
      for (let i = 0; i < s.xyz.length / 3; i++) {
        times.push(Cesium.JulianDate.addSeconds(t0, i * j.step, new Cesium.JulianDate()));
        vals.push(new Cesium.Cartesian3(s.xyz[3 * i], s.xyz[3 * i + 1], s.xyz[3 * i + 2]));
      }
      if (!times.length) continue;
      prop.addSamples(times, vals);
      let e = satEnts.get(s.norad);
      const col = satColor(s.prio);
      if (!e) {
        e = viewer.entities.add({
          id: "sat-" + s.norad, name: s.name, position: prop,
          point: {
            pixelSize: 8, outlineColor: Cesium.Color.BLACK, outlineWidth: 1,
            color: new Cesium.CallbackProperty(() => (e._look?.visible ? Cesium.Color.LIME : e._look && e._look.el > 0 ? Cesium.Color.ORANGE : col), false),
          },
          label: { text: s.name, font: "12px sans-serif", pixelOffset: new Cesium.Cartesian2(0, -14), fillColor: Cesium.Color.WHITE, showBackground: true, backgroundColor: Cesium.Color.BLACK.withAlpha(0.45), scaleByDistance: new Cesium.NearFarScalar(1e6, 1, 4e7, 0.6) },
          path: { leadTime: 50 * 60, trailTime: 50 * 60, width: 1, resolution: 60, material: col.withAlpha(0.55) },
        });
        satEnts.set(s.norad, e);
      } else {
        e.position = prop;
        e.name = s.name;
        e.label.text = s.name;
      }
      e._prio = s.prio;
    }
    for (const [n, e] of satEnts) if (!keep.has(n)) { viewer.entities.remove(e); satEnts.delete(n); }
    orbitWin = [t0, Cesium.JulianDate.addHours(t0, hours, new Cesium.JulianDate())];
  } catch (err) {
    console.warn("orbits", err);
  } finally {
    orbitLoading = false;
  }
}

// 每 250 ms：前端換算方位仰角、更新天空圖與選取資訊
function tick(time) {
  if (!enuInv) return;
  if (orbitWin && (Cesium.JulianDate.lessThan(time, Cesium.JulianDate.addMinutes(orbitWin[0], 10, new Cesium.JulianDate())) ||
      Cesium.JulianDate.greaterThan(time, Cesium.JulianDate.addMinutes(orbitWin[1], -60, new Cesium.JulianDate())))) {
    loadOrbits(time);
  }
  const tmp = new Cesium.Cartesian3();
  for (const e of satEnts.values()) {
    const p = e.position.getValue(time);
    if (!p) { e._look = null; continue; }
    const v = Cesium.Matrix4.multiplyByPoint(enuInv, p, tmp);
    const r = Cesium.Cartesian3.magnitude(v);
    const el = Math.asin(v.z / r) * R2D;
    const az = ((Math.atan2(v.x, v.y) * R2D) + 360) % 360;
    let rate = null;
    const p1 = e.position.getValue(Cesium.JulianDate.addSeconds(time, 1, new Cesium.JulianDate()));
    const p0 = e.position.getValue(Cesium.JulianDate.addSeconds(time, -1, new Cesium.JulianDate()));
    if (p1 && p0) rate = (Cesium.Cartesian3.distance(p1, stationPos) - Cesium.Cartesian3.distance(p0, stationPos)) / 2000;
    e._look = { az, el, range: r / 1000, rate, visible: el >= effAt(az) };
    const g = Cesium.Cartographic.fromCartesian(p);
    e._alt = g ? g.height / 1000 : null;
  }
  drawSky(time);
  updateSel(time);
  drawDop(time);
  updateSatCells();
}

// ───────── 天空圖 ─────────
function drawSky(time) {
  const cv = $("#sky"), g = cv.getContext("2d");
  const W = cv.width, C = W / 2, R = C - 18;
  const rr = (el) => R * (90 - Math.max(el, 0)) / 90;
  const xy = (az, el) => [C + rr(el) * Math.sin(az * D2R), C - rr(el) * Math.cos(az * D2R)];
  g.clearRect(0, 0, W, W);
  g.fillStyle = "#0d1117"; g.beginPath(); g.arc(C, C, R, 0, 2 * Math.PI); g.fill();
  if (H?.eff) {
    g.fillStyle = "rgba(139,148,158,0.35)";
    g.beginPath();
    for (let a = 0; a <= 360; a++) { const [x, y] = xy(a, 0); a ? g.lineTo(x, y) : g.moveTo(x, y); }
    for (let a = 360; a >= 0; a--) { const [x, y] = xy(a, effAt(a)); g.lineTo(x, y); }
    g.fill();
    g.strokeStyle = "#ffa657"; g.lineWidth = 1; g.beginPath();
    for (let a = 0; a <= 360; a++) { const [x, y] = xy(a, H.terrain[a % 360]); a ? g.lineTo(x, y) : g.moveTo(x, y); }
    g.stroke();
  }
  g.strokeStyle = "#30363d"; g.lineWidth = 1;
  for (const el of [0, 30, 60]) { g.beginPath(); g.arc(C, C, rr(el), 0, 2 * Math.PI); g.stroke(); }
  g.beginPath(); g.moveTo(C - R, C); g.lineTo(C + R, C); g.moveTo(C, C - R); g.lineTo(C, C + R); g.stroke();
  g.fillStyle = "#8b949e"; g.font = "11px sans-serif"; g.textAlign = "center"; g.textBaseline = "middle";
  [["N", 0], ["E", 90], ["S", 180], ["W", 270]].forEach(([t, a]) => { const [x, y] = xy(a, -9); g.fillText(t, C + (x - C) * 1.0, y); });
  g.fillText("30°", C + 4, C - rr(30) + 7); g.fillText("60°", C + 4, C - rr(60) + 7);
  if (selTrack && selTrack.rows.length) {
    g.lineWidth = 2;
    let prev = null;
    for (const r of selTrack.rows) {
      if (r.el < 0) { prev = null; continue; }
      const [x, y] = xy(r.az, r.el);
      if (prev) { g.strokeStyle = r.visible ? "#3fb950" : "#d29922"; g.beginPath(); g.moveTo(prev[0], prev[1]); g.lineTo(x, y); g.stroke(); }
      prev = [x, y];
    }
  }
  for (const [n, e] of satEnts) {
    const l = e._look;
    if (!l || l.el < 0) continue;
    const [x, y] = xy(l.az, l.el);
    g.fillStyle = l.visible ? "#3fb950" : "#d29922";
    g.beginPath(); g.arc(x, y, n === selNorad ? 5 : 3.5, 0, 2 * Math.PI); g.fill();
    g.fillStyle = "#e6edf3"; g.textAlign = "left"; g.fillText(e.name.replace(/^FORMOSAT[- ]?/i, "FS"), x + 6, y - 6);
  }
  const vis = [...satEnts.values()].filter((e) => e._look?.visible).length;
  $("#skyInfo").innerHTML = `天空圖 ${fmtT(Cesium.JulianDate.toIso8601(time))}（${tzLabel()}）｜可通聯 ${vis} 顆<br>灰：有效遮蔽　橘線：地形＋近場　綠：可通聯`;
}

// ───────── 選取 ─────────
function selectSat(norad, fly) {
  selNorad = norad;
  const e = satEnts.get(norad);
  if (e && viewer.selectedEntity !== e) viewer.selectedEntity = e;
  if (fly && e) viewer.flyTo(e, { duration: 1, offset: new Cesium.HeadingPitchRange(0, -0.6, 3.5e6) });
  drawStation();
  renderSats();
}

function updateSel(time) {
  const box = $("#selInfo");
  const e = selNorad && satEnts.get(selNorad);
  if (!e) { box.hidden = true; return; }
  box.hidden = false;
  const s = SATS.find((x) => x.norad === selNorad) || {};
  const l = e._look;
  let next = "";
  if (PASSES) {
    const now = Cesium.JulianDate.toDate(time).getTime();
    const p = PASSES.passes.find((p) => p.norad === selNorad && p.segs.length && new Date(p.segs[p.segs.length - 1].los).getTime() > now);
    if (p) next = `下一次可用：${fmtT(p.segs[0].aos)}～${fmtT(p.segs[p.segs.length - 1].los, false)}，最大仰角 ${p.max_el.toFixed(1)}°`;
  }
  let trk = "";
  if (selPass && selPass.norad === selNorad) {
    const sg = selPass.segs[0];
    trk = sg ? `<a class="btn ghost" href="/api/track.csv?norad=${selNorad}&aos=${encodeURIComponent(sg.aos)}&los=${encodeURIComponent(selPass.segs[selPass.segs.length - 1].los)}&step=1" download>下載指向／都卜勒表（1 s）</a>` : "";
  }
  box.innerHTML = `<b>${esc(e.name)}</b>（NORAD ${selNorad}）<br>
    ${l ? `方位 ${l.az.toFixed(1)}°　仰角 <span class="${l.visible ? "vis" : "dim"}">${l.el.toFixed(1)}°</span>　斜距 ${Math.round(l.range)} km<br>
    高度 ${e._alt ? Math.round(e._alt) : "—"} km　有效遮蔽 ${effAt(l.az).toFixed(2)}°　${l.visible ? '<span class="tag ok">可通聯</span>' : '<span class="tag">不可見</span>'}<br>
    ${dopLine(l)}` : "（此時刻無軌道資料）<br>"}
    TLE：${esc(s.src || "—")}，曆元齡 ${s.age_d ?? "—"} 天<br>${next}<div class="actions">${trk}</div>`;
}

function dopLine(l) {
  if (l.rate == null) return "";
  const [fd, fu] = satFreq(selNorad);
  const dn = dopDown(l.rate, fd), up = dopUp(l.rate, fu);
  return `斜距變化率 ${l.rate >= 0 ? "+" : ""}${l.rate.toFixed(3)} km/s（${l.rate >= 0 ? "遠離" : "接近"}）<br>
    下行 ${fd} MHz：都卜勒 <b>${fmtHz(dn)}</b>，接收 ${(fd + dn / 1e6).toFixed(6)} MHz<br>
    上行 ${fu} MHz：預補償 ${fmtHz(up)}，發射 ${(fu + up / 1e6).toFixed(6)} MHz<br>`;
}

// ───────── 都卜勒曲線 ─────────
function drawDop(time) {
  const box = $("#dopBox");
  if (!selTrack || !selTrack.rows.length || !selPass || selTrack.norad !== selPass.norad) { box.hidden = true; return; }
  box.hidden = false;
  const R = selTrack.rows, sm = selTrack.summary || {};
  const cv = $("#dop"), g = cv.getContext("2d"), W = cv.width, Hh = cv.height;
  const L = 52, Rm = 10, T = 10, B = 24;
  const t0 = new Date(R[0].t).getTime(), t1 = new Date(R[R.length - 1].t).getTime();
  let m = 1;
  for (const r of R) m = Math.max(m, Math.abs(r.doppler_hz), Math.abs(r.up_offset_hz));
  const ymax = Math.ceil(m / 1e4) * 1e4;
  const X = (t) => L + (t - t0) / Math.max(t1 - t0, 1) * (W - L - Rm);
  const Y = (hz) => T + (1 - (hz + ymax) / (2 * ymax)) * (Hh - T - B);
  g.clearRect(0, 0, W, Hh);
  g.fillStyle = "#0d1117"; g.fillRect(0, 0, W, Hh);
  g.strokeStyle = "#30363d"; g.lineWidth = 1; g.fillStyle = "#8b949e"; g.font = "10px sans-serif";
  g.textAlign = "right"; g.textBaseline = "middle";
  for (let k = -2; k <= 2; k++) {
    const hz = ymax * k / 2, y = Y(hz);
    g.beginPath(); g.moveTo(L, y); g.lineTo(W - Rm, y); g.stroke();
    g.fillText(`${(hz / 1000).toFixed(0)} kHz`, L - 4, y);
  }
  g.textAlign = "center"; g.textBaseline = "top";
  for (let k = 0; k <= 4; k++) {
    const t = t0 + (t1 - t0) * k / 4, x = X(t);
    g.beginPath(); g.moveTo(x, T); g.lineTo(x, Hh - B); g.stroke();
    g.fillText(fmtT(new Date(t).toISOString(), false), x, Hh - B + 4);
  }
  // 上行預補償（虛線）
  g.setLineDash([5, 4]); g.strokeStyle = "#a371f7"; g.lineWidth = 1.5; g.beginPath();
  R.forEach((r, i) => { const x = X(new Date(r.t).getTime()), y = Y(r.up_offset_hz); i ? g.lineTo(x, y) : g.moveTo(x, y); });
  g.stroke(); g.setLineDash([]);
  // 下行都卜勒（實線：可用段綠、其餘灰）
  g.lineWidth = 2;
  for (let i = 1; i < R.length; i++) {
    const a = R[i - 1], b = R[i];
    g.strokeStyle = a.visible && b.visible ? "#3fb950" : "#6e7681";
    g.beginPath(); g.moveTo(X(new Date(a.t).getTime()), Y(a.doppler_hz)); g.lineTo(X(new Date(b.t).getTime()), Y(b.doppler_hz)); g.stroke();
  }
  // 目前時刻
  const now = Cesium.JulianDate.toDate(time).getTime();
  let cur = "";
  if (now >= t0 && now <= t1) {
    const x = X(now);
    g.strokeStyle = "#ffa657"; g.lineWidth = 1; g.beginPath(); g.moveTo(x, T); g.lineTo(x, Hh - B); g.stroke();
    let j = R.findIndex((r) => new Date(r.t).getTime() >= now); if (j < 0) j = R.length - 1;
    const r = R[j];
    g.fillStyle = "#ffa657"; g.beginPath(); g.arc(x, Y(r.doppler_hz), 3.5, 0, 2 * Math.PI); g.fill();
    cur = `｜目前 下行 ${fmtHz(r.doppler_hz)}、上行 ${fmtHz(r.up_offset_hz)}、變化率 ${r.dop_rate_hz_s.toFixed(0)} Hz/s`;
  }
  $("#dopTitle").textContent = `${selTrack.name}（${selTrack.norad}）${fmtT(R[0].t)}～${fmtT(R[R.length - 1].t, false)}`;
  $("#dopInfo").innerHTML = `<span style="color:#3fb950">━</span> 下行 ${sm.down_mhz} MHz 接收頻移（灰＝遮蔽或低於作業仰角）　<span style="color:#a371f7">┅</span> 上行 ${sm.up_mhz} MHz 預補償<br>
    下行範圍 ${fmtHz(sm.down_min_hz ?? 0)}～${fmtHz(sm.down_max_hz ?? 0)}，最大變化率 ${Math.round(sm.rate_max_hz_s ?? 0)} Hz/s${cur}`;
}
$("#dopClose").addEventListener("click", () => { selTrack = null; $("#dopBox").hidden = true; });

// ───────── 地面站設定 ─────────
function fillStn() {
  const f = $("#fStn"), st = S.station;
  f.name.value = st.name; f.lat.value = st.lat; f.lon.value = st.lon;
  f.ground_m.value = st.ground_m ?? ""; f.mast_m.value = st.mast_m; f.geoid_m.value = st.geoid_m;
  f.min_el.value = S.min_el; f.freq_mhz.value = S.freq_mhz; f.uplink_mhz.value = S.uplink_mhz; f.keyhole_el.value = S.keyhole_el;
  f.tz_hours.value = S.tz_hours; f.use_terrain.checked = S.use_terrain;
  const tb = $("#obsTable tbody");
  tb.innerHTML = "";
  S.obstacles.forEach((o) => addObsRow(o));
  $("#stnName").textContent = `${st.name}｜${st.lat.toFixed(4)}°N ${st.lon.toFixed(4)}°E`;
  $("#tlePref").value = S.tle_pref; $("#autoAgi").checked = S.auto_agi; $("#autoCt").checked = S.auto_celestrak;
}
function addObsRow(o = { az_from: 0, az_to: 10, el: 10, note: "" }) {
  const tr = document.createElement("tr");
  tr.innerHTML = `<td><input type="number" step="0.5" value="${o.az_from}"></td><td><input type="number" step="0.5" value="${o.az_to}"></td>
    <td><input type="number" step="0.1" value="${o.el}"></td><td><input class="note" value="${esc(o.note)}"></td><td><button type="button" class="x">✕</button></td>`;
  tr.querySelector(".x").addEventListener("click", () => tr.remove());
  $("#obsTable tbody").appendChild(tr);
}
$("#btnObsAdd").addEventListener("click", () => addObsRow());
function setPick(on) { pickMode = on; $("#pickHint").hidden = !on; $("#btnPick").classList.toggle("on", on); }
$("#btnPick").addEventListener("click", () => setPick(!pickMode));
document.addEventListener("keydown", (e) => { if (e.key === "Escape") setPick(false); });

$("#fStn").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target, n = (x) => Number(x.value);
  const obs = $$("#obsTable tbody tr").map((tr) => {
    const i = tr.querySelectorAll("input");
    return { az_from: Number(i[0].value), az_to: Number(i[1].value), el: Number(i[2].value), note: i[3].value };
  });
  const ns = structuredClone(S);
  Object.assign(ns.station, { name: f.name.value.trim() || "地面站", lat: n(f.lat), lon: n(f.lon), ground_m: f.ground_m.value.trim() === "" ? null : n(f.ground_m), mast_m: n(f.mast_m), geoid_m: n(f.geoid_m) });
  Object.assign(ns, { min_el: n(f.min_el), freq_mhz: n(f.freq_mhz), uplink_mhz: n(f.uplink_mhz), keyhole_el: n(f.keyhole_el), tz_hours: n(f.tz_hours), use_terrain: f.use_terrain.checked, obstacles: obs });
  await saveSettings(ns, $("#stnMsg"));
});

async function saveSettings(ns, msgEl) {
  try {
    const r = await api("/api/settings", jbody("PUT", ns));
    S = ns;
    fillStn();
    if (msgEl) { msgEl.className = "msg"; msgEl.textContent = r.recompute ? "已儲存，重算地形遮蔽中…" : "已儲存"; }
    if (r.recompute) { await waitHorizon(); flyHome(); } else { await loadHorizon(); }
    if (msgEl && r.recompute) msgEl.textContent = "已儲存，地形遮蔽已更新";
    drawStation();
    if (PASSES) computePasses();
  } catch (e) {
    if (msgEl) { msgEl.className = "msg err"; msgEl.textContent = e.message; }
  }
}

async function loadHorizon() {
  H = await api("/api/horizon");
  renderHorizon();
  return H;
}
async function waitHorizon() {
  for (let i = 0; i < 600; i++) {
    await loadHorizon();
    if (!H.busy && H.horizon) return H;
    await new Promise((r) => setTimeout(r, 1000));
  }
  return H;
}
function renderHorizon() {
  const chip = $("#chipHorizon");
  if (H.busy || !H.horizon) {
    chip.className = "chip warn"; chip.textContent = "地形：" + (H.message || "計算中…");
    $("#horizonInfo").textContent = H.message || "";
    return;
  }
  const h = H.horizon, m = h.mask.reduce((a, b) => (b.el > a.el ? b : a));
  const src = { Moi: "內政部 20 m DTM", Cop: "Copernicus GLO-30", Sea: "無資料（0 m）" };
  chip.className = "chip ok";
  chip.textContent = `地形：最大 ${m.el.toFixed(2)}°（方位 ${m.az}°）`;
  $("#groundHint").textContent = `目前地面海拔 ${h.ground_m} m（${h.ground_auto ? "DEM 自動：" + src[h.ground_src] : "手動輸入"}），天線海拔 ${h.antenna_m} m`;
  $("#horizonInfo").innerHTML = `天線海拔 ${h.antenna_m} m，取樣到 ${H.max_dist_m / 1000} km，折射係數 k=${(+H.k_refraction).toFixed(3)}；
    取樣來源：內政部 ${h.share.moi}%、Copernicus ${h.share.cop}%、海面 ${h.share.sea}%（${fmtT(h.computed_at)} 計算）`;
  let rows = "<tr><th>方位區間</th><th>最大遮蔽</th><th>方位</th><th>距離</th><th>地物高</th><th>來源</th></tr>";
  for (let a = 0; a < 360; a += 30) {
    const seg = h.mask.slice(a, a + 30), x = seg.reduce((p, q) => (q.el > p.el ? q : p));
    rows += `<tr><td>${a}–${a + 29}°</td><td>${x.el.toFixed(2)}°</td><td>${x.az}°</td><td>${(x.dist_m / 1000).toFixed(1)} km</td><td>${Math.round(x.h_m)} m</td><td>${src[x.src]}</td></tr>`;
  }
  $("#horizonTable").innerHTML = rows;
}

// ───────── 衛星 ─────────
async function loadSats() {
  SATS = await api("/api/sats");
  renderSats();
}
function ageCls(d) { return d == null ? "dim" : d > 7 ? "tag bad" : d > 3 ? "tag warn" : "tag ok"; }
function renderSats() {
  const tb = $("#satTable tbody");
  tb.innerHTML = "";
  SATS.forEach((s, i) => {
    const tr = document.createElement("tr");
    if (s.norad === selNorad) tr.className = "sel";
    tr.innerHTML = `<td>${i + 1}</td><td>${s.norad}</td><td title="${esc(s.ct_error || "")}">${esc(s.name || "（未知）")}${s.ct_error && !s.src ? '<br><small class="msg err">' + esc(s.ct_error) + "</small>" : ""}</td>
      <td>${s.src ? `<span class="tag">${s.src}</span>` : '<span class="tag bad">無</span>'}</td>
      <td><span class="${ageCls(s.age_d)}">${s.age_d ?? "—"}</span></td>
      <td class="fq" title="${s.freq_custom ? "個別設定" : "使用預設頻率"}">${s.freq_custom ? "<b>" : ""}${s.down_mhz ?? "—"}<br>${s.up_mhz ?? "—"}${s.freq_custom ? "</b>" : ""}</td><td class="ae" data-n="${s.norad}">—</td>
      <td><button class="x fqb" title="設定此衛星的下行／上行頻率">✎</button><button class="x up" title="提高優先序">▲</button><button class="x dn" title="降低優先序">▼</button>${s.manual ? '<button class="x mn" title="移除手動 TLE">M✕</button>' : ""}<button class="x del" title="移除">✕</button></td>`;
    tr.addEventListener("click", (ev) => { if (ev.target.tagName !== "BUTTON") selectSat(s.norad, true); });
    tr.querySelector(".fqb").addEventListener("click", () => editFreq(s));
    tr.querySelector(".up").addEventListener("click", () => move(i, -1));
    tr.querySelector(".dn").addEventListener("click", () => move(i, 1));
    tr.querySelector(".del").addEventListener("click", async () => {
      if (!confirm(`移除 ${s.name}（${s.norad}）？`)) return;
      SATS = await api(`/api/sats/${s.norad}`, { method: "DELETE" });
      S.sats = SATS.map((x) => x.norad);
      afterSatChange();
    });
    const mn = tr.querySelector(".mn");
    if (mn) mn.addEventListener("click", async () => { SATS = await api(`/api/sats/${s.norad}/manual`, { method: "DELETE" }); afterSatChange(); });
    tb.appendChild(tr);
  });
  updateSatCells();
}
function updateSatCells() {
  $$("#satTable td.ae").forEach((td) => {
    const e = satEnts.get(Number(td.dataset.n));
    const l = e && e._look;
    td.innerHTML = l ? `<span class="${l.visible ? "vis" : "dim"}">${l.az.toFixed(0)}° / ${l.el.toFixed(1)}°</span>` : "—";
  });
}
async function editFreq(s) {
  const [fd, fu] = satFreq(s.norad);
  const v = prompt(`${s.name}（${s.norad}）的「下行,上行」頻率 MHz\n例：2245.5,2067.25；留空＝改回預設（${S.freq_mhz},${S.uplink_mhz}）`, s.freq_custom ? `${fd},${fu}` : "");
  if (v === null) return;
  const ns = structuredClone(S);
  ns.sat_freqs = ns.sat_freqs || {};
  if (v.trim() === "") delete ns.sat_freqs[s.norad];
  else {
    const a = v.split(/[,，\s/]+/).map(Number).filter((x) => x > 0);
    if (a.length !== 2) { alert("請輸入兩個正數：下行,上行"); return; }
    ns.sat_freqs[s.norad] = { down_mhz: a[0], up_mhz: a[1] };
  }
  await saveSettings(ns, $("#satMsg"));
  await loadSats();
  if (selPass && selPass.norad === s.norad) selectPass(selPass, true);
}
async function move(i, d) {
  const j = i + d;
  if (j < 0 || j >= SATS.length) return;
  const ids = SATS.map((s) => s.norad);
  [ids[i], ids[j]] = [ids[j], ids[i]];
  SATS = await api("/api/sats/order", jbody("POST", { sats: ids }));
  S.sats = ids;
  afterSatChange();
}
async function afterSatChange() {
  renderSats();
  await loadOrbits();
  if (PASSES) computePasses();
}
$("#fAdd").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const ids = $("#addIds").value.split(/[\s,，、;]+/).map((x) => parseInt(x, 10)).filter((x) => x > 0);
  const m = $("#satMsg");
  if (!ids.length) { m.className = "msg err"; m.textContent = "請輸入 NORAD ID"; return; }
  m.className = "msg"; m.textContent = "下載中…";
  try {
    const r = await api("/api/sats", jbody("POST", { norad: ids }));
    SATS = r.sats; S.sats = SATS.map((x) => x.norad);
    m.textContent = `新增 ${r.added.length} 顆；CelesTrak 成功 ${r.celestrak.ok}、查無 ${r.celestrak.not_found}、失敗 ${r.celestrak.error}`;
    $("#addIds").value = "";
    afterSatChange();
  } catch (e) { m.className = "msg err"; m.textContent = e.message; }
});
$("#btnCt").addEventListener("click", async (ev) => {
  const b = ev.target, m = $("#satMsg");
  b.disabled = true; m.className = "msg"; m.textContent = "下載 CelesTrak…";
  try {
    const r = await api("/api/tle/refresh", { method: "POST" });
    SATS = r.sats; m.textContent = `CelesTrak：更新 ${r.ok}、查無 ${r.not_found}、失敗 ${r.error}（每顆至少間隔 60 秒）`;
    afterSatChange();
  } catch (e) { m.className = "msg err"; m.textContent = e.message; }
  b.disabled = false;
});
$("#btnAgi").addEventListener("click", async (ev) => {
  const b = ev.target, m = $("#satMsg");
  b.disabled = true; m.className = "msg"; m.textContent = "檢查 AGI DataUpdate…";
  try {
    const r = await api("/api/agi/check", { method: "POST" });
    SATS = r.sats; m.textContent = "AGI：" + r.message;
    afterSatChange();
  } catch (e) { m.className = "msg err"; m.textContent = e.message; }
  b.disabled = false;
  refreshData();
});
["tlePref", "autoAgi", "autoCt"].forEach((id) => $("#" + id).addEventListener("change", async () => {
  const ns = structuredClone(S);
  ns.tle_pref = $("#tlePref").value; ns.auto_agi = $("#autoAgi").checked; ns.auto_celestrak = $("#autoCt").checked;
  await saveSettings(ns, $("#satMsg"));
  await loadSats();
  await loadOrbits();
}));
$("#btnManual").addEventListener("click", async () => {
  const m = $("#satMsg");
  try {
    const r = await api("/api/sats/manual", jbody("POST", { name: $("#manName").value, text: $("#manText").value }));
    SATS = r.sats; S.sats = SATS.map((x) => x.norad);
    m.className = "msg"; m.textContent = `已加入手動 TLE：${r.ids.join(", ")}`;
    $("#manText").value = ""; $("#manName").value = "";
    afterSatChange();
  } catch (e) { m.className = "msg err"; m.textContent = e.message; }
});

// ───────── 過頂預報 ─────────
async function computePasses() {
  const days = $("#days").value, b = $("#btnPasses");
  b.disabled = true;
  $("#passSummary").textContent = "計算中…";
  try {
    PASSES = await api(`/api/passes?days=${days}`);
    renderPasses();
  } catch (e) {
    $("#passSummary").textContent = e.message;
  }
  b.disabled = false;
  $("#lnkCsv").href = `/api/passes.csv?days=${days}`;
}
$("#btnPasses").addEventListener("click", computePasses);
$("#onlyUsable").addEventListener("change", renderPasses);
function renderPasses() {
  if (!PASSES) return;
  const P = PASSES.passes, only = $("#onlyUsable").checked;
  const usable = P.filter((p) => p.segs.length);
  const sched = usable.filter((p) => p.segs.some((s) => s.scheduled));
  const lost = P.reduce((a, p) => a + p.lost_s, 0);
  $("#passSummary").innerHTML = `${PASSES.days} 天內幾何過頂 ${P.length} 次、可用 ${usable.length} 次、排入排程 ${sched.length} 次（轉台回轉保留 ${PASSES.slew_s} s）；
    作業仰角＋地形＋近場遮蔽合計損失 ${Math.round(lost / 60)} 分鐘。時間為 ${tzLabel()}。`;
  const tb = $("#passTable tbody");
  tb.innerHTML = "";
  for (const p of P) {
    if (only && !p.segs.length) continue;
    const a = p.segs.length ? p.segs[0].aos : p.geo_aos, z = p.segs.length ? p.segs[p.segs.length - 1].los : p.geo_los;
    const conf = p.segs.find((s) => s.conflict);
    const st = !p.segs.length ? '<span class="tag">不可用</span>' : p.segs.every((s) => s.scheduled) ? '<span class="tag ok">排入</span>'
      : p.segs.some((s) => s.scheduled) ? `<span class="tag warn">部分</span>` : `<span class="tag bad" title="與 ${esc(conf?.conflict)} 衝突">衝突</span>`;
    const tr = document.createElement("tr");
    if (selPass && selPass.norad === p.norad && selPass.geo_aos === p.geo_aos) tr.className = "sel";
    tr.innerHTML = `<td>${esc(p.name)}</td><td>${fmtT(a)}</td><td>${fmtT(z, false)}</td>
      <td>${p.max_el.toFixed(1)}°${p.keyhole ? ' <span class="tag warn" title="接近天頂，方位-仰角座架可能追不上">K</span>' : ""}</td>
      <td title="損失 ${fmtDur(p.lost_s)}（作業仰角＋地形＋近場遮蔽）">${fmtDur(p.usable_s)}${p.segs.length > 1 ? ` <span class="tag" title="被地形切成 ${p.segs.length} 段">${p.segs.length}段</span>` : ""}</td>
      <td title="下行 ${p.down_mhz} MHz；最大頻移變化率 ${Math.round(p.dop_rate_max)} Hz/s">${p.segs.length ? `±${p.dop_max_khz.toFixed(1)}k` : '<span class="dim">—</span>'}</td><td>${st}</td>`;
    tr.addEventListener("click", () => selectPass(p));
    tb.appendChild(tr);
  }
  updateNextChip();
}
async function selectPass(p, keepClock) {
  selPass = p;
  renderPasses();
  try {
    selTrack = await api(`/api/track?norad=${p.norad}&aos=${encodeURIComponent(p.geo_aos)}&los=${encodeURIComponent(p.geo_los)}&step=5`);
  } catch (e) { selTrack = null; }
  if (keepClock) return;
  const t = Cesium.JulianDate.fromIso8601(p.segs.length ? p.segs[0].aos : p.geo_aos);
  viewer.clock.currentTime = Cesium.JulianDate.addSeconds(t, -60, new Cesium.JulianDate());
  viewer.clock.multiplier = 10;
  viewer.clock.shouldAnimate = true;
  selectSat(p.norad, false);
}
function updateNextChip() {
  const c = $("#chipNext");
  if (!PASSES) return;
  const now = Date.now();
  let best = null;
  for (const p of PASSES.passes) for (const s of p.segs) {
    if (!s.scheduled || new Date(s.los).getTime() < now) continue;
    if (!best || s.aos < best.s.aos) best = { p, s };
  }
  if (!best) { c.className = "chip"; c.textContent = "下一次可用過頂：—"; return; }
  const dt = (new Date(best.s.aos).getTime() - now) / 60000;
  c.className = dt <= 0 ? "chip ok" : "chip";
  c.textContent = dt <= 0 ? `通聯中：${best.p.name}（到 ${fmtT(best.s.los, false)}）` : `下一次：${best.p.name} ${fmtT(best.s.aos, false)}（${Math.round(dt)} 分後，${best.s.max_el.toFixed(0)}°）`;
}

// ───────── 過頂報表 ─────────
function rptQuery() {
  const q = new URLSearchParams();
  const d = $("#rptDate").value;
  if (d) q.set("date", d);
  q.set("days", $("#rptDays").value);
  const sats = $("#rptSats").value.split(/[\s,，、;]+/).map((x) => parseInt(x, 10)).filter((x) => x > 0);
  if (sats.length) q.set("sats", sats.join(","));
  const me = $("#rptMinEl").value.trim();
  if (me !== "") q.set("min_el", me);
  q.set("usable", $("#rptUsable").checked ? "1" : "0");
  if ($("#rptSched").checked) q.set("sched", "1");
  return q.toString();
}
function updRptLink() { $("#lnkRptCsv").href = "/api/passes.csv?" + rptQuery(); }
function localDate(off = 0) {
  const d = new Date(Date.now() + tzOff() + off * 86400e3);
  return d.toISOString().slice(0, 10);
}
["rptDate", "rptDays", "rptSats", "rptMinEl", "rptUsable", "rptSched"].forEach((id) => $("#" + id).addEventListener("change", updRptLink));
$("#btnReport").addEventListener("click", () => window.open("/report?" + rptQuery(), "_blank"));

// ───────── 資料更新 ─────────
async function refreshData() {
  try {
    const s = await api("/api/status");
    const a = s.agi, m = a.meta;
    $("#agiInfo").innerHTML = m ? `<b>AGI 發布</b><span>${fmtT(m.last_modified)}</span><b>下載時間</b><span>${fmtT(m.downloaded_at)}</span>
      <b>大小</b><span>${(m.size / 1048576).toFixed(1)} MB，${m.tle_count} 筆 TLE</span><b>SHA-256</b><span>${m.sha_verified ? "已與 AGI 公布值比對相符" : "AGI 未公布（未比對）"}</span>
      <b>來源</b><span>${esc(m.url)}</span><b>狀態</b><span>${esc(a.status.message || "—")}${a.status.running && a.status.total ? `（${Math.round(a.status.done / a.status.total * 100)}%）` : ""}</span>`
      : `<b>狀態</b><span>${esc(a.status.message || "尚未下載")}</span>`;
    const chip = $("#chipAgi");
    if (m) {
      const age = (Date.now() - new Date(m.last_modified).getTime()) / 86400e3;
      chip.className = "chip " + (age > 3 ? "warn" : "ok");
      chip.textContent = `AGI：${fmtT(m.last_modified)}`;
    } else { chip.className = "chip warn"; chip.textContent = "AGI：未下載"; }
    const d = s.dem;
    $("#demInfo").innerHTML = `<b>內政部 DTM</b><span>${d.moi_files ?? "—"} 個縣市檔、${d.moi_sheets ?? "—"} 個分幅（站點 165 km 內）</span>
      <b>Copernicus</b><span>${d.cop_tiles ?? "—"} 幅（另 ${d.cop_sea_tiles ?? 0} 幅為海面）</span><b>資料目錄</b><span>${esc(s.data_dir)}</span>
      <b>模式</b><span>${s.offline ? "離線（不自動連線）" : "線上"}；版本 ${s.version}</span>`;
    const ev = await api("/api/events");
    $("#events").innerHTML = ev.map((e) => `<div class="${e.level}">${fmtT(e.t)} ${esc(e.msg)}</div>`).join("");
  } catch (e) { console.warn(e); }
}

// ───────── 時鐘 ─────────
function clock() {
  const now = new Date();
  $("#clkLocal").textContent = `${fmtT(now.toISOString())} ${tzLabel()}`;
  $("#clkUtc").textContent = now.toISOString().replace("T", " ").slice(0, 19) + " UTC";
  updateNextChip();
}

// ───────── 啟動 ─────────
(async function main() {
  S = await api("/api/settings");
  fillStn();
  $("#rptDate").value = localDate();
  updRptLink();
  initViewer();
  clock();
  setInterval(clock, 1000);
  flyHome();
  loadSats().then(() => loadOrbits());
  refreshData();
  setInterval(refreshData, 15000);
  setInterval(() => loadSats().catch(() => {}), 60000);
  await waitHorizon();
  drawStation();
  computePasses();
})().catch((e) => { document.body.insertAdjacentHTML("afterbegin", `<div style="color:#f85149;padding:8px">啟動失敗：${esc(e.message)}</div>`); });
