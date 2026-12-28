// StoryMap 重播器：讀 /api/maneuver/story 的節點樹（export_storymap.py 錄自 Streamlit 版），依序畫出。
// 節點格式見 scripts/storymap_export/fake_streamlit.py。
'use strict';
const $ = id => document.getElementById(id);
const P = new URLSearchParams(location.search);
let LANG = P.get('lang') || localStorage.getItem('man_lang') || window.SITE_LANG_DEFAULT || 'zh';
if (!['zh', 'ja', 'en'].includes(LANG)) LANG = 'zh';
const MAX_CASE = 42;   // 1–41：Streamlit 快照；42 起：Rust 原生案例（index.json 標 native）
let CASE = parseCase(P.get('case'));
let INDEX = null;

function parseCase(s) {
  if (!s) return null;
  const m = String(s).match(/(\d+)/);
  if (!m) return null;
  const n = +m[1];
  return n >= 1 && n <= MAX_CASE ? n : null;
}

const UI = {
  title: { zh: '📖 StoryMap 案例', ja: '📖 StoryMap 事例', en: '📖 StoryMap case studies' },
  back: { zh: '← 案例總覽', ja: '← 事例一覧', en: '← All cases' },
  tool: { zh: '🛰 機動偵測工具', ja: '🛰 マヌーバ検出ツール', en: '🛰 Maneuver tool' },
  globe: { zh: '← 3D 地球儀', ja: '← 3D 地球儀', en: '← 3D globe' },
  caseno: { zh: '案例 {n}', ja: '事例 {n}', en: 'Case {n}' },
  enter: { zh: '進入案例 →', ja: '事例へ →', en: 'Open case →' },
  native: { zh: '本案例為 Rust 版原生頁面（資料日 {d}），數字由評估報告產生；即時查詢請用機動偵測工具頁。', ja: '本事例は Rust 版のネイティブページ（データ日 {d}）で、数値は評価報告から生成している。リアルタイム照会は機動検知ツールを使用。', en: 'This case is a native Rust-edition page (data as of {d}); its numbers are generated from the evaluation report. Use the maneuver tool page for live queries.' },
  partial: { zh: '部分內容未能匯出', ja: '一部未エクスポート', en: 'partially exported' },
  snap: {
    zh: '本頁為 Streamlit 版 StoryMap 的靜態快照（匯出日 {d}）：圖表、表格與數字凍結在匯出當日的資料；互動控制項（滑桿、輸入框、按鈕）只顯示預設值，不能操作。需要即時計算請用機動偵測工具頁。',
    ja: '本ページは Streamlit 版 StoryMap の静的スナップショット（エクスポート日 {d}）である。図表・数値はエクスポート当日のデータで固定され、対話式の操作部品（スライダー、入力欄、ボタン）は既定値のみ表示し操作できない。リアルタイム計算はマヌーバ検出ツールのページを使う。',
    en: 'This page is a static snapshot of the Streamlit StoryMap (exported {d}): charts, tables and numbers are frozen at the export date, and interactive controls (sliders, inputs, buttons) show only their default values. Use the maneuver tool page for live computation.',
  },
  widget: { zh: '互動控制項（快照中固定為預設值）', ja: '対話式の操作部品（スナップショットでは既定値に固定）', en: 'Interactive control (fixed at its default in this snapshot)' },
  button: { zh: '按鈕（快照中未執行）', ja: 'ボタン（スナップショットでは未実行）', en: 'Button (not run in this snapshot)' },
  xerr: { zh: '⚠ 匯出時此段無法產生', ja: '⚠ エクスポート時にこの部分を生成できなかった', en: '⚠ This part could not be generated at export time' },
  rows: { zh: '共 {n} 列，只顯示前 {m} 列', ja: '全 {n} 行のうち先頭 {m} 行のみ表示', en: '{n} rows in total; first {m} shown' },
  prev: { zh: '← 上一個案例', ja: '← 前の事例', en: '← Previous case' },
  next: { zh: '下一個案例 →', ja: '次の事例 →', en: 'Next case →' },
  loading: { zh: '載入中…', ja: '読み込み中…', en: 'Loading…' },
  fail: { zh: '載入失敗：', ja: '読み込み失敗：', en: 'Failed to load: ' },
  localvid: { zh: '（影片檔僅在本機版提供）', ja: '（動画ファイルはローカル版のみ）', en: '(video file available in the local version only)' },
};
const u = (k, o) => { let s = (UI[k] || {})[LANG] || (UI[k] || {}).zh || k; if (o) for (const [a, b] of Object.entries(o)) s = s.replaceAll('{' + a + '}', b); return s; };

// ── 迷你 Markdown ───────────────────────────────────────────────────────────
const esc = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const COLORS = { red: '#ff7b72', orange: '#ffa657', green: '#56d364', blue: '#79c0ff', violet: '#d2a8ff', gray: '#8b949e', grey: '#8b949e', rainbow: '#f0883e', primary: '#ff7b72' };

function fixHref(h) {
  // Streamlit 版內部深連結 ?mode=storymap&case=caseN → 本頁
  if (/^\?/.test(h) || /mode=storymap/.test(h)) {
    const q = new URLSearchParams(h.replace(/^[^?]*\?/, ''));
    if (q.get('mode') === 'storymap' || q.get('case')) {
      const n = parseCase(q.get('case'));
      return '/maneuver/story?' + (n ? 'case=' + n + '&' : '') + 'lang=' + LANG;
    }
    if (q.get('mode') === 'tool') return '/maneuver?' + h.replace(/^[^?]*\?/, '');
  }
  return h;
}

function inline(s, html) {
  // 先保護行內 code
  const codes = [];
  s = s.replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return '\u0000' + (codes.length - 1) + '\u0000'; });
  if (!html) s = esc(s);
  s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (_, a, h) => `<img alt="${a}" src="${h}" style="max-width:100%">`);
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g, (_, t, h) => {
    const hh = fixHref(h.replace(/&amp;/g, '&'));
    const ext = /^https?:/.test(hh);
    return `<a href="${esc(hh)}"${ext ? ' target="_blank" rel="noopener"' : ''}>${t}</a>`;
  });
  s = s.replace(/(^|[\s(（])(https?:\/\/[^\s<)）]+)/g, (_, p, h) => `${p}<a href="${h}" target="_blank" rel="noopener">${h}</a>`);
  s = s.replace(/:(red|orange|green|blue|violet|gray|grey|rainbow|primary)\[([^\]]+)\]/g, (_, c, t) => `<span style="color:${COLORS[c]}">${t}</span>`);
  s = s.replace(/:(red|orange|green|blue|violet|gray|grey|primary)-background\[([^\]]+)\]/g, (_, c, t) => `<span style="background:${COLORS[c]}33;padding:0 3px;border-radius:3px">${t}</span>`);
  s = s.replace(/:material\/[a-z_]+:/g, '');
  s = s.replace(/\*\*\*([^*]+)\*\*\*/g, '<b><i>$1</i></b>');
  s = s.replace(/\*\*([\s\S]+?)\*\*/g, '<b>$1</b>');
  s = s.replace(/__([^_]+)__/g, '<b>$1</b>');
  s = s.replace(/(^|[^*\w])\*(?!\s)([^*\n]+?)\*(?!\w)/g, '$1<i>$2</i>');
  s = s.replace(/(^|[^\w])_(?!\s)([^_\n]+?)_(?!\w)/g, '$1<i>$2</i>');
  s = s.replace(/~~([^~]+)~~/g, '<s>$1</s>');
  s = s.replace(/ {2,}\n/g, '<br>');
  s = s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${esc(codes[+i])}</code>`);
  return s;
}

function splitRow(l) {
  return l.trim().replace(/^\|/, '').replace(/\|$/, '').split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, '|'));
}

function md(src, html) {
  const lines = String(src).replace(/\r/g, '').split('\n');
  const out = [];
  let i = 0;
  let para = [];
  const flush = () => { if (para.length) { out.push('<p>' + inline(para.join('\n'), html) + '</p>'); para = []; } };
  while (i < lines.length) {
    const l = lines[i];
    const t = l.trim();
    if (!t) { flush(); i++; continue; }
    if (/^```/.test(t)) {
      flush();
      const buf = []; i++;
      while (i < lines.length && !/^```/.test(lines[i].trim())) buf.push(lines[i++]);
      i++;
      out.push('<pre><code>' + esc(buf.join('\n')) + '</code></pre>');
      continue;
    }
    if (/^\$\$/.test(t)) {
      flush();
      const buf = [t.replace(/^\$\$/, '')]; i++;
      if (!/\$\$$/.test(t.slice(2)) || t === '$$') { while (i < lines.length && !/\$\$$/.test(lines[i].trim())) buf.push(lines[i++]); buf.push((lines[i++] || '').replace(/\$\$$/, '')); }
      out.push('<pre><code>' + esc(buf.join('\n').replace(/\$\$$/, '')) + '</code></pre>');
      continue;
    }
    let m;
    if ((m = t.match(/^(#{1,6})\s+(.*)$/))) { flush(); const n = Math.min(6, m[1].length + 1); out.push(`<h${n}>${inline(m[2], html)}</h${n}>`); i++; continue; }
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(t)) { flush(); out.push('<hr>'); i++; continue; }
    if (t.startsWith('|') && i + 1 < lines.length && /^\|?\s*:?-{2,}/.test(lines[i + 1].trim())) {
      flush();
      const head = splitRow(t);
      const al = splitRow(lines[i + 1]).map(c => /^:-+:$/.test(c) ? 'center' : /-:$/.test(c) ? 'right' : '');
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].trim().startsWith('|')) rows.push(splitRow(lines[i++]));
      out.push('<div style="overflow:auto"><table><thead><tr>' + head.map((c, j) => `<th style="text-align:${al[j] || 'left'}">${inline(c, html)}</th>`).join('') +
        '</tr></thead><tbody>' + rows.map(r => '<tr>' + r.map((c, j) => `<td style="text-align:${al[j] || 'left'}">${inline(c, html)}</td>`).join('') + '</tr>').join('') + '</tbody></table></div>');
      continue;
    }
    if (/^>/.test(t)) {
      flush();
      const buf = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) buf.push(lines[i++].replace(/^\s*>\s?/, ''));
      out.push('<blockquote>' + md(buf.join('\n'), html) + '</blockquote>');
      continue;
    }
    if (/^([-*+]|\d+[.)])\s+/.test(t)) {
      flush();
      const r = listBlock(lines, i, html);
      out.push(r.html); i = r.next;
      continue;
    }
    if (html && /^<\/?[a-zA-Z][^>]*>/.test(t)) {
      // 原始 HTML 區塊：收集到空行為止
      flush();
      const buf = [];
      while (i < lines.length && lines[i].trim()) buf.push(lines[i++]);
      out.push(buf.join('\n'));
      continue;
    }
    para.push(l.replace(/^\s+/, ''));
    i++;
  }
  flush();
  return out.join('');
}

function listBlock(lines, i, html) {
  const ind = lines[i].match(/^\s*/)[0].length;
  const ordered = /^\s*\d+[.)]/.test(lines[i]);
  const items = [];
  while (i < lines.length) {
    const l = lines[i];
    if (!l.trim()) {
      // 空行後若仍是同層清單則繼續
      if (i + 1 < lines.length && /^\s*([-*+]|\d+[.)])\s+/.test(lines[i + 1]) && lines[i + 1].match(/^\s*/)[0].length >= ind) { i++; continue; }
      break;
    }
    const li = l.match(/^\s*/)[0].length;
    const mm = l.match(/^\s*([-*+]|\d+[.)])\s+(.*)$/);
    if (mm && li === ind) { items.push({ text: [mm[2]], sub: [] }); i++; continue; }
    if (li > ind && items.length) {
      if (mm) { const r = listBlock(lines, i, html); items[items.length - 1].sub.push(r.html); i = r.next; continue; }
      items[items.length - 1].text.push(l.trim()); i++; continue;
    }
    if (li < ind || mm) break;
    if (items.length) { items[items.length - 1].text.push(l.trim()); i++; continue; }
    break;
  }
  const tag = ordered ? 'ol' : 'ul';
  return { html: `<${tag}>` + items.map(it => '<li>' + inline(it.text.join('\n'), html) + it.sub.join('') + '</li>').join('') + `</${tag}>`, next: i };
}

// ── 節點重播 ────────────────────────────────────────────────────────────────
const el = (tag, cls, htmlStr) => { const e = document.createElement(tag); if (cls) e.className = cls; if (htmlStr != null) e.innerHTML = htmlStr; return e; };
const PLOTS = [];

function darkLayout(lay) {
  lay = lay || {};
  const transparent = c => !c || c === 'white' || c === '#fff' || c === '#ffffff' || c === 'rgb(255,255,255)' || c === '#FFFFFF';
  if (transparent(lay.paper_bgcolor)) lay.paper_bgcolor = '#161b22';
  if (transparent(lay.plot_bgcolor)) lay.plot_bgcolor = '#0d1117';
  lay.font = Object.assign({ color: '#c9d1d9', family: "'Segoe UI','Microsoft JhengHei',sans-serif" }, lay.font || {});
  if (lay.font.color === 'black' || lay.font.color === '#000' || lay.font.color === '#000000') lay.font.color = '#c9d1d9';
  for (const k of Object.keys(lay)) {
    if (/^[xy]axis\d*$/.test(k) || k === 'zaxis') {
      const ax = lay[k];
      if (!ax.gridcolor) ax.gridcolor = '#283039';
      if (!ax.zerolinecolor) ax.zerolinecolor = '#3a434e';
      if (!ax.linecolor) ax.linecolor = '#3a434e';
      if (ax.automargin === undefined) ax.automargin = true;  // Streamlit 主題會自動留邊；原圖 margin 常設很小
    }
  }
  if (!lay.xaxis) lay.xaxis = { gridcolor: '#283039', zerolinecolor: '#3a434e', automargin: true };
  if (!lay.yaxis) lay.yaxis = { gridcolor: '#283039', zerolinecolor: '#3a434e', automargin: true };
  if (lay.title && lay.title.text && lay.margin && lay.margin.t !== undefined && lay.margin.t < 40) lay.margin.t = 40;
  if (lay.legend && transparent(lay.legend.bgcolor)) lay.legend.bgcolor = 'rgba(0,0,0,0)';
  if (lay.scene) for (const a of ['xaxis', 'yaxis', 'zaxis']) { lay.scene[a] = Object.assign({ gridcolor: '#283039', backgroundcolor: '#0d1117' }, lay.scene[a] || {}); }
  if (lay.polar) { lay.polar.bgcolor = lay.polar.bgcolor || '#0d1117'; }
  if (lay.geo) { if (transparent(lay.geo.bgcolor)) lay.geo.bgcolor = '#0d1117'; }
  for (const a of lay.annotations || []) if (a.font && (a.font.color === 'black' || a.font.color === '#000')) a.font.color = '#c9d1d9';
  lay.autosize = true;
  delete lay.width;
  return lay;
}

function cellHtml(v) {
  if (v === null || v === undefined) return ['<span style="color:#6e7681">None</span>', ''];
  if (typeof v === 'boolean') return [v ? '✔' : '✘', 'num'];
  if (typeof v === 'number') return [String(v), 'num'];
  const s = String(v);
  return [esc(s), /^-?[\d,]+(\.\d+)?(e[+-]?\d+)?%?$/i.test(s) ? 'num' : ''];
}

function renderNodes(nodes, parent) {
  for (const n of nodes || []) {
    try { renderNode(n, parent); } catch (e) { parent.appendChild(el('div', 'xerr', esc(String(e)))); }
  }
}

function renderNode(n, parent) {
  switch (n.t) {
    case 'title': parent.appendChild(el('h1', null, inline(n.s, n.html))); break;
    case 'header': LAST_H = String(n.s || ''); parent.appendChild(el('h2', null, inline(n.s, n.html))); break;
    case 'subheader': parent.appendChild(el('h3', null, inline(n.s, n.html))); break;
    case 'markdown': parent.appendChild(el('div', 'md', md(n.s, n.html))); break;
    case 'caption': parent.appendChild(el('div', 'cap md', md(n.s, n.html))); break;
    case 'text': { const p = el('pre', 'code'); p.textContent = n.s; parent.appendChild(p); break; }
    case 'code': case 'latex': { const p = el('pre', 'code'); p.textContent = n.s; parent.appendChild(p); break; }
    case 'divider': parent.appendChild(el('hr', 'div')); break;
    case 'alert': parent.appendChild(el('div', 'alert md a-' + n.kind, md(n.s, false))); break;
    case 'metric': {
      const d = el('div', 'kpi');
      d.appendChild(el('div', 'l', inline(String(n.label), false)));
      d.appendChild(el('div', 'v', esc(n.value == null ? '—' : n.value)));
      if (n.delta != null && n.delta !== '') {
        const neg = /^\s*[-−]/.test(n.delta);
        let cls = neg ? 'down' : 'up';
        if (n.delta_color === 'inverse') cls = neg ? 'up' : 'down';
        if (n.delta_color === 'off') cls = '';
        d.appendChild(el('div', 'd ' + cls, (neg ? '↓ ' : '↑ ') + esc(n.delta)));
      }
      parent.appendChild(d); break;
    }
    case 'table': {
      const w = el('div', 'tw' + (n.static ? ' static' : ''));
      const t = el('table', 'df');
      let h = '<thead><tr>' + n.cols.map(c => `<th>${esc(c)}</th>`).join('') + '</tr></thead><tbody>';
      n.rows.forEach((r, i) => {
        h += '<tr>' + r.map((v, j) => {
          const [s, cls] = cellHtml(v);
          const st = n.styles && n.styles[i] && n.styles[i][j] ? n.styles[i][j] : '';
          // 淺色背景（Styler 標示）→ 字改深色才看得清楚
          const st2 = st && /background(-color)?:\s*#?[a-f0-9]{3,6}|background(-color)?:\s*[a-z]+/i.test(st) && !/color:(?!.*background)/.test(st.replace(/background-color/g, '')) ? st + ';color:#111' : st;
          return `<td class="${cls}"${st2 ? ` style="${esc(st2)}"` : ''}>${s}</td>`;
        }).join('') + '</tr>';
      });
      t.innerHTML = h + '</tbody>';
      w.appendChild(t); parent.appendChild(w);
      if (n.n_total > n.rows.length) parent.appendChild(el('div', 'tnote', u('rows', { n: n.n_total.toLocaleString(), m: n.rows.length })));
      break;
    }
    case 'plotly': {
      const d = el('div', 'plot');
      const lay = darkLayout(n.fig.layout);
      if (lay.height) d.style.height = lay.height + 'px';
      parent.appendChild(d);
      PLOTS.push([d, n.fig.data || [], lay]);
      break;
    }
    case 'image': {
      const f = el('figure', 'img');
      f.style.margin = '10px 0';
      const im = el('img'); im.src = n.src; im.loading = 'lazy'; if (n.width) im.style.width = n.width + 'px';
      f.appendChild(im);
      if (n.caption) f.appendChild(el('figcaption', 'cap', inline(String(n.caption), false)));
      parent.appendChild(f);
      // 案例 14 ⑧ 檢測成功定義示範圖（快照）→ 附即時重算按鈕
      if (CASE === 14 && /^⑧/.test(LAST_H.trim()) && !parent.querySelector('.live-successdef')) parent.appendChild(liveBlock('successdef', lt('sd_btn')));
      break;
    }
    case 'video': {
      const yt = (n.src || '').match(/(?:youtu\.be\/|youtube\.com\/watch\?v=|youtube\.com\/embed\/)([A-Za-z0-9_-]{6,})/);
      if (yt) {
        const v = el('div', 'vid');
        v.innerHTML = `<iframe src="https://www.youtube-nocookie.com/embed/${yt[1]}" allow="accelerometer; encrypted-media; gyroscope; picture-in-picture; fullscreen" allowfullscreen loading="lazy" referrerpolicy="strict-origin-when-cross-origin"></iframe>`;
        parent.appendChild(v);
      } else if (n.local) {
        parent.appendChild(el('div', 'wdg', '🎬 ' + esc(n.src) + ' ' + u('localvid')));
      } else {
        const v = el('div', 'vid'); v.innerHTML = `<video controls preload="metadata" src="${esc(n.src)}"></video>`; parent.appendChild(v);
      }
      break;
    }
    case 'columns': {
      const g = el('div', 'cols');
      g.style.gridTemplateColumns = n.spec.map(w => w + 'fr').join(' ');
      for (const c of n.cols) { const d = el('div'); renderNodes(c, d); g.appendChild(d); }
      parent.appendChild(g); break;
    }
    case 'container': {
      const d = el('div', n.border ? 'box' : null);
      renderNodes(n.c, d); parent.appendChild(d); break;
    }
    case 'expander': {
      const d = el('details', 'exp');
      if (n.expanded) d.open = true;
      d.appendChild(el('summary', null, inline(n.label, false)));
      const body = el('div');
      d.appendChild(body);
      renderNodes(n.c, body);
      // 收合中的 Plotly 圖：展開時再重排尺寸
      d.addEventListener('toggle', () => { if (d.open) d.querySelectorAll('.js-plotly-plot').forEach(p => Plotly.Plots.resize(p)); });
      parent.appendChild(d); break;
    }
    case 'tabs': {
      const bar = el('div', 'tabbar');
      const panes = [];
      n.labels.forEach((lb, i) => {
        const b = el('button', i === 0 ? 'on' : null, inline(lb, false));
        const p = el('div', 'tabpane'); if (i) p.style.display = 'none';
        renderNodes(n.tabs[i], p);
        b.onclick = () => {
          bar.querySelectorAll('button').forEach(x => x.classList.remove('on')); b.classList.add('on');
          panes.forEach((x, j) => { x.style.display = j === i ? '' : 'none'; });
          p.querySelectorAll('.js-plotly-plot').forEach(x => Plotly.Plots.resize(x));
        };
        bar.appendChild(b); panes.push(p);
      });
      parent.appendChild(bar); panes.forEach(p => parent.appendChild(p)); break;
    }
    case 'widget': {
      const lk = CASE === 14 && n.kind === 'button' ? liveKind(n.label) : null;
      if (lk) { parent.appendChild(liveBlock(lk, n.label)); break; }
      let s;
      if (n.kind === 'button') s = `▶ <b>${inline(n.label, false)}</b> — ${u('button')}`;
      else if (n.kind === 'download') s = `⬇ <b>${inline(n.label, false)}</b>`;
      else s = `🎛 ${inline(n.label, false)}：<b>${esc(n.value == null ? '' : String(n.value))}</b> — ${u('widget')}`;
      parent.appendChild(el('div', 'wdg', s)); break;
    }
    case 'json': { const p = el('pre', 'code'); p.textContent = JSON.stringify(n.v, null, 2); parent.appendChild(p); break; }
    case 'export_error': parent.appendChild(el('div', 'xerr', `${u('xerr')}${n.where ? '（' + esc(n.where) + '）' : ''}<br><code>${esc(n.msg || '')}</code>`)); break;
    default: break;
  }
}

// ── 案例 14 即時重算（/api/maneuver/tasa/*；只在單機版含完整版 space_db.duckdb 時可用）─────────
// 快照只存按鈕文字：依文字比對 Block 1 與曲線法重現版兩個按鈕，改成真的按鈕；⑧ 示範圖後面加一個即時重算按鈕。
// Block 3（LOSO L3）：Rust HistGB 現場訓練 23 折（tasa_l3.rs），特徵沿用凍結特徵表。
const LT = {
  avail_no: {
    zh: '即時重算僅在單機版含完整資料庫（space_db.duckdb）模式下開放；本環境無法即時重算，故按鈕停用。',
    ja: 'リアルタイム再計算は完全版データベース（space_db.duckdb）を含むスタンドアロン版でのみ利用できる。この環境では再計算できないため、ボタンは無効。',
    en: 'Live recompute is only available in the standalone build with the full database (space_db.duckdb); it cannot run in this environment, so the button is disabled.',
  },
  running: { zh: '正在對資料庫重新查詢 TLE 並跑偵測……', ja: 'データベースに対してTLEを再照会し、検知を実行中……', en: 'Querying the database for TLEs and running detection……' },
  running_b3: { zh: '正在對 23 星做留一衛星交叉驗證訓練＋門檻網格搜尋……', ja: '23機に対してLeave-One-Satellite-Out交差検証訓練＋閾値グリッドサーチを実行中……', en: 'Running leave-one-satellite-out training + threshold grid search on 23 satellites……' },
  b3_ok: {
    zh: '即時重算完成：LOSO 訓練 {n} 顆衛星，平均 F1 = {v}（現場訓練＋評估，非讀檔）。',
    ja: 'リアルタイム再計算が完了：LOSO訓練 {n}機、平均F1 = {v}（その場で訓練・評価、ファイル読み込みではない）。',
    en: 'Live recompute complete: LOSO-trained {n} satellites, mean F1 = {v} (trained and evaluated on the spot, not read from a file).',
  },
  b3_cap: {
    zh: '即時重算 23 星平均 F1 = {v}，對照②所用之凍結數字 L3=0.457——小幅差異同樣來自資料庫新鮮度，而非演算法不同（兩者呼叫的是同一套 LOSO 疊加式融合邏輯）。',
    ja: 'リアルタイム再計算の23機平均F1 = {v}。②で使用した凍結済み数値 L3=0.457 と比較すると若干の差があるが、これも同様にデータベースの鮮度によるものであり、アルゴリズムが異なるわけではない（両者とも同一のLOSO疊加式融合ロジックを呼び出している）。',
    en: 'The live-recomputed 23-satellite mean F1 = {v}. Compared against the frozen L3=0.457 figure used in section ②, the small difference again comes from database freshness, not a different algorithm (both call the same LOSO stacked-fusion logic).',
  },
  running_curve: { zh: '正在對 23 星重跑前向預測誤差法與LOWESS平滑殘差法……', ja: '23機に対して前向き予測誤差法とLOWESS平滑残差法を再実行中……', en: 'Re-running the forward-prediction-error and LOWESS-smoothed-residual methods on 23 satellites……' },
  sd_btn: { zh: '▶ 即時重算 Jason-3 示範（現場查詢資料庫）', ja: '▶ Jason-3 の例をリアルタイム再計算（データベースをその場で照会）', en: '▶ Live-recompute the Jason-3 demo (queries the database on the spot)' },
  meta: { zh: '計算時間 {s} 秒｜{at}{c}', ja: '計算時間 {s} 秒｜{at}{c}', en: 'computed in {s} s | {at}{c}' },
  cached: { zh: '（30 分鐘內快取）', ja: '（30分以内のキャッシュ）', en: ' (cached, ≤30 min)' },
  err: { zh: '即時重算失敗：', ja: 'リアルタイム再計算に失敗：', en: 'Live recompute failed: ' },
  b1_ok: {
    zh: '即時重算完成：{n} 顆衛星 × {m} 種方法，現場計算完畢（非讀檔）。',
    ja: 'リアルタイム再計算が完了：{n}機 × {m}手法、その場で計算済み（ファイル読み込みではない）。',
    en: 'Live recompute complete: {n} satellites x {m} methods, computed on the spot (not read from a file).',
  },
  b1_cap: {
    zh: '即時重算之「{h}」23 星平均 F1 = {v}（與①的凍結 14 星數字可能有小幅差異，原因是資料庫仍持續有新 TLE 進來，屬預期中的資料新鮮度差異，非計算錯誤）。',
    ja: 'リアルタイム再計算の「{h}」23機平均F1 = {v}（①の凍結済み14機の数値と若干異なる場合があるが、これはデータベースに新しいTLEが継続的に追加されているためのデータ鮮度の差であり、計算誤りではない）。',
    en: 'The live-recomputed 23-satellite mean F1 for "{h}" = {v} (this may differ slightly from the frozen 14-satellite number in section ① because the database keeps receiving new TLEs — an expected data-freshness difference, not a computation error).',
  },
  cv_h14: { zh: '14 顆原始標竿：TASA 原文數字 vs 本專案重現版', ja: '14機の原初ベンチマーク：TASA原文数値 vs 本プロジェクト再現版', en: "14 original benchmark satellites: TASA's published figures vs. this project's reproduction" },
  cv_h9: { zh: '9 顆延伸衛星：本專案曲線法重現版（TASA從未測試過這9星）', ja: '延伸衛星9機：本プロジェクト曲線法再現版（TASAはこの9機を一度もテストしていない）', en: "9 extension satellites: this project's curve-method reproduction (TASA never tested these 9)" },
  cv_tp: { zh: 'TASA · Polynomial Fit（迭代最佳）F1', ja: 'TASA・Polynomial Fit（反復最良）F1', en: 'TASA · Polynomial Fit (best iterative) F1' },
  cv_tl: { zh: 'TASA · LOWESS（迭代最佳）F1', ja: 'TASA・LOWESS（反復最良）F1', en: 'TASA · LOWESS (best iterative) F1' },
  cv_mp: { zh: '本專案重現版 · 前向預測誤差法 F1', ja: '本プロジェクト再現版・前向き予測誤差法 F1', en: "This project's reproduction · predict-error F1" },
  cv_ml: { zh: '本專案重現版 · LOWESS平滑殘差法 F1', ja: '本プロジェクト再現版・LOWESS平滑残差法 F1', en: "This project's reproduction · LOWESS-resid F1" },
  cv_tab: { zh: '逐星明細（Recall＝TASA 簡報的「平均成功率」）', ja: '衛星ごとの明細（Recall＝TASA資料の「平均成功率」）', en: 'Per-satellite detail (Recall = the "mean success rate" in TASA\'s briefing)' },
  cv_cap: {
    zh: '曲線法重現版採用本專案凍結、非逐星調參之全域參數（前向預測誤差法：deg=1,k=50,n_iter=1；LOWESS平滑殘差法：k=20,n_iter=1，與 `tasa19/23_ext_arena.py` 的 GLOBAL_CFG 一致），現場對 `space_db.duckdb` 重新查詢並計算，非讀取凍結檔。',
    ja: '曲線法再現版は本プロジェクトの凍結済み、衛星ごとの調整を行わない全域パラメータを採用（前向き予測誤差法：deg=1,k=50,n_iter=1；LOWESS平滑残差法：k=20,n_iter=1、`tasa19/23_ext_arena.py` のGLOBAL_CFGと一致）。`space_db.duckdb` にその場で再照会・計算しており、凍結ファイルの読み込みではない。',
    en: "The curve-method reproduction uses this project's frozen, non-per-satellite-tuned global parameters (predict-error: deg=1, k=50, n_iter=1; LOWESS-resid: k=20, n_iter=1, matching `tasa19/23_ext_arena.py`'s GLOBAL_CFG); queried `space_db.duckdb` fresh and computed on the spot — not reading a frozen file.",
  },
  sd_stats: {
    zh: '以 Jason-3（NORAD {id}）示範，全歷史（即時重算）：真實機動 {n} 次｜命中 {tp}｜漏檢 {fn}｜虛檢 {fp}　Precision={p}　Recall={r}　F1={f}',
    ja: 'Jason-3（NORAD {id}）を例に、全履歴（リアルタイム再計算）：実際の機動 {n} 回｜命中 {tp}｜漏検 {fn}｜虚検 {fp}　Precision={p}　Recall={r}　F1={f}',
    en: 'Using Jason-3 (NORAD {id}) as the example, full history (live recompute): {n} actual maneuvers | {tp} hits | {fn} misses | {fp} false alarms   Precision={p}   Recall={r}   F1={f}',
  },
  sd_sig: { zh: '位準位移訊號 (km)', ja: 'レベルシフト信号 (km)', en: 'Level-shift signal (km)' },
  sd_thr: { zh: '門檻 ±6σ', ja: '閾値 ±6σ', en: 'threshold ±6σ' },
  sd_title: {
    zh: 'Jason-3 位準位移訊號 · 示範窗 2016-01-14 ~ 2016-02-20（橘色實心＝真實機動窗；淺色＝±1.5天容差；藍線＝偵測時刻）',
    ja: 'Jason-3 レベルシフト信号 · 例示区間 2016-01-14 ~ 2016-02-20（橙色濃＝実際の機動窓；薄＝±1.5日の許容範囲；青線＝検知時刻）',
    en: 'Jason-3 level-shift signal · demo window 2016-01-14 to 2016-02-20 (solid orange = actual window; light = ±1.5-day tolerance; blue = detections)',
  },
};
const lt = (k, o) => { let s = (LT[k] || {})[LANG] || (LT[k] || {}).zh || k; if (o) for (const [a, b] of Object.entries(o)) s = s.replaceAll('{' + a + '}', b); return s; };
let TASA_AVAIL = null;
function tasaAvailable() {
  if (!TASA_AVAIL) TASA_AVAIL = fetch('/api/maneuver/tasa/status').then(r => r.ok ? r.json() : null).then(j => !!(j && j.available)).catch(() => false);
  return TASA_AVAIL;
}
let LAST_H = '';

function liveKind(label) {
  const s = String(label || '');
  if (/Block 3/.test(s)) return 'block3';
  if (/Block 1/.test(s)) return 'block1';
  if (/曲線法(重現|再現)版|curve-method reproduction/.test(s)) return 'curve';
  return null;
}

function f3(v) { return v == null || !isFinite(v) ? '—' : (+v).toFixed(3); }
const meanOf = a => { const v = a.filter(x => x != null && isFinite(x)); return v.length ? v.reduce((p, q) => p + q, 0) / v.length : NaN; };

function tableEl(cols, rows) {
  const w = el('div', 'tw');
  const t = el('table', 'df');
  t.innerHTML = '<thead><tr>' + cols.map(c => `<th>${esc(c)}</th>`).join('') + '</tr></thead><tbody>' +
    rows.map(r => '<tr>' + r.map(v => { const [s, cls] = cellHtml(v); return `<td class="${cls}">${s}</td>`; }).join('') + '</tr>').join('') + '</tbody>';
  w.appendChild(t);
  return w;
}

function kpiEl(label, value, delta) {
  const d = el('div', 'kpi');
  d.appendChild(el('div', 'l', esc(label)));
  d.appendChild(el('div', 'v', esc(value)));
  if (delta != null) { const neg = /^\s*-/.test(delta); d.appendChild(el('div', 'd ' + (neg ? 'down' : 'up'), (neg ? '↓ ' : '↑ ') + esc(delta))); }
  return d;
}

function metaLine(j) {
  return el('div', 'cap', esc(lt('meta', { s: (+j.elapsed_s || 0).toFixed(1), at: j.computed_at || '', c: j.cached ? lt('cached') : '' })));
}

function renderBlock1(j, out) {
  const rows = j.rows || [];
  const names = [...new Set(rows.map(r => r.name))].sort();
  const methods = [...new Set(rows.map(r => r.method))].sort();   // 同 pandas pivot_table：欄、列皆排序
  const v = {};
  for (const r of rows) v[r.name + '\u0000' + r.method] = r.f1;
  out.appendChild(el('div', 'alert md a-success', md(lt('b1_ok', { n: new Set(rows.map(r => r.norad)).size, m: methods.length }), false)));
  out.appendChild(tableEl(['name', ...methods], names.map(n => [n, ...methods.map(m => { const x = v[n + '\u0000' + m]; return x == null ? null : f3(x); })])));
  const h = '迭代+位準位移(k=6,headline)';
  if (methods.includes(h)) out.appendChild(el('div', 'cap md', md(lt('b1_cap', { h, v: f3(meanOf(names.map(n => v[n + '\u0000' + h]))) }), false)));
  out.appendChild(metaLine(j));
}

function renderBlock3(j, out) {
  const rows = (j.rows || []).slice().sort((a, b) => b.f1 - a.f1);
  const m = f3(meanOf(rows.map(r => r.f1)));
  out.appendChild(el('div', 'alert md a-success', md(lt('b3_ok', { n: rows.length, v: m }), false)));
  out.appendChild(tableEl(['norad', 'name', 'cls', 'th_add', 'th_veto', 'precision', 'recall', 'f1'],
    rows.map(r => [r.norad, r.name, r.cls, r.th_add, r.th_veto, f3(r.precision), f3(r.recall), f3(r.f1)])));
  out.appendChild(el('div', 'cap md', md(lt('b3_cap', { v: m }), false)));
  out.appendChild(metaLine(j));
}

function renderCurve(j, out) {
  const rows = j.rows || [];
  const pick = (scope, fam) => rows.filter(r => r.scope === scope && r.family === fam).map(r => r.f1);
  const p14 = meanOf(pick('14原始', 'predict_error')), l14 = meanOf(pick('14原始', 'lowess_resid'));
  const p9 = meanOf(pick('9延伸', 'predict_error')), l9 = meanOf(pick('9延伸', 'lowess_resid'));
  const sgn = x => (x >= 0 ? '+' : '') + x.toFixed(3);
  out.appendChild(el('h3', null, esc(lt('cv_h14'))));
  const g = el('div', 'cols'); g.style.gridTemplateColumns = '1fr 1fr';
  const c1 = el('div'), c2 = el('div');
  c1.appendChild(kpiEl(lt('cv_tp'), '0.46')); c1.appendChild(kpiEl(lt('cv_mp'), f3(p14), isFinite(p14) ? sgn(p14 - 0.46) : null));
  c2.appendChild(kpiEl(lt('cv_tl'), '0.52')); c2.appendChild(kpiEl(lt('cv_ml'), f3(l14), isFinite(l14) ? sgn(l14 - 0.52) : null));
  g.appendChild(c1); g.appendChild(c2); out.appendChild(g);
  out.appendChild(el('h3', null, esc(lt('cv_h9'))));
  const g2 = el('div', 'cols'); g2.style.gridTemplateColumns = '1fr 1fr';
  const d1 = el('div'), d2 = el('div');
  d1.appendChild(kpiEl(lt('cv_mp'), f3(p9))); d2.appendChild(kpiEl(lt('cv_ml'), f3(l9)));
  g2.appendChild(d1); g2.appendChild(d2); out.appendChild(g2);
  const ex = el('details', 'exp');
  ex.appendChild(el('summary', null, esc(lt('cv_tab'))));
  ex.appendChild(tableEl(['norad', 'name', 'scope', 'family', 'precision', 'recall', 'f1'],
    rows.map(r => [r.norad, r.name, r.scope, r.family, f3(r.precision), f3(r.recall), f3(r.f1)])));
  out.appendChild(ex);
  out.appendChild(el('div', 'cap md', md(lt('cv_cap'), false)));
  out.appendChild(metaLine(j));
}

function renderSuccessDef(j, out) {
  const s = j.stats || {};
  out.appendChild(el('div', 'alert md a-info', md(lt('sd_stats', { id: j.norad, n: s.n_ev, tp: s.tp, fn: s.fn, fp: s.fp, p: (+s.precision).toFixed(2), r: (+s.recall).toFixed(2), f: (+s.f1).toFixed(2) }), false)));
  const [w0, w1] = j.win.map(x => Date.parse(x));
  const tol = (j.tol_d || 1.5) * 86400e3;
  const shapes = [];
  for (const e of j.ev || []) {
    const ws = Date.parse(e.ws), we = Date.parse(e.we);
    if (!(w0 <= we && ws <= w1)) continue;
    shapes.push({ type: 'rect', xref: 'x', yref: 'paper', x0: new Date(ws - tol).toISOString(), x1: new Date(we + tol).toISOString(), y0: 0, y1: 1, fillcolor: '#ffd9a0', opacity: 0.25, line: { width: 0 } });
    shapes.push({ type: 'rect', xref: 'x', yref: 'paper', x0: e.ws, x1: e.we, y0: 0, y1: 1, fillcolor: '#e2841e', opacity: 0.9, line: { width: 0 } });
  }
  for (const d of j.dets || []) {
    const x = Date.parse(d);
    if (w0 <= x && x <= w1) shapes.push({ type: 'line', xref: 'x', yref: 'paper', x0: d, x1: d, y0: 0, y1: 1, line: { color: '#79c0ff', width: 1.6 } });
  }
  const sd = +s.sd;
  const x = j.sig.t;
  const thr = 6 * sd;
  const data = [
    { x, y: j.sig.sig, type: 'scatter', mode: 'lines', name: lt('sd_sig'), line: { color: '#58a6ff', width: 1.2 } },
    { x: [x[0], x[x.length - 1]], y: [thr, thr], type: 'scatter', mode: 'lines', name: `${lt('sd_thr')} (σ=${sd.toExponential(2)})`, line: { color: '#8b949e', dash: 'dash', width: 1 } },
    { x: [x[0], x[x.length - 1]], y: [-thr, -thr], type: 'scatter', mode: 'lines', showlegend: false, line: { color: '#8b949e', dash: 'dash', width: 1 } },
  ];
  const lay = darkLayout({ title: { text: lt('sd_title'), font: { size: 12 } }, height: 420, shapes, margin: { t: 50 }, yaxis: { title: { text: 'km' } }, xaxis: {}, legend: { x: 1, xanchor: 'right', y: 1 } });
  const d = el('div', 'plot'); d.style.height = '420px';
  out.appendChild(d);
  Plotly.newPlot(d, data, lay, { responsive: true, displaylogo: false });
  out.appendChild(metaLine(j));
}

// 回傳一個容器：先放快照原樣的按鈕說明，確認可用後換成真按鈕
function liveBlock(kind, label) {
  const box = el('div', 'live-' + kind);
  const ph = el('div', 'wdg', `▶ <b>${inline(label, false)}</b> — ${u('button')}`);
  box.appendChild(ph);
  tasaAvailable().then(ok => {
    if (!ok) { ph.insertAdjacentHTML('afterend', `<div class="cap">${esc(lt('avail_no'))}</div>`); return; }
    const b = el('button', null, inline(label, false));
    const out = el('div');
    b.onclick = async () => {
      b.disabled = true;
      out.innerHTML = '';
      out.appendChild(el('div', 'cap', esc(lt(kind === 'curve' ? 'running_curve' : kind === 'block3' ? 'running_b3' : 'running'))));
      try {
        const r = await fetch('/api/maneuver/tasa/' + kind);
        const j = await r.json().catch(() => ({}));
        out.innerHTML = '';
        if (r.status === 403 || r.status === 404) { out.appendChild(el('div', 'cap', esc(lt('avail_no')))); b.style.display = 'none'; return; }
        if (!r.ok) throw new Error(j.error || r.status);
        if (kind === 'block1') renderBlock1(j, out);
        else if (kind === 'curve') renderCurve(j, out);
        else if (kind === 'block3') renderBlock3(j, out);
        else renderSuccessDef(j, out);
      } catch (e) {
        out.innerHTML = '';
        out.appendChild(el('div', 'alert a-error', esc(lt('err') + e.message)));
      } finally { b.disabled = false; }
    };
    box.replaceChild(b, ph);
    box.appendChild(out);
  });
  return box;
}

function drawPlots() {
  // 逐一延後繪製，避免一次大量 Plotly.newPlot 卡住畫面
  const cfg = { responsive: true, displaylogo: false };
  const io = 'IntersectionObserver' in window ? new IntersectionObserver(es => {
    for (const e of es) if (e.isIntersecting) { io.unobserve(e.target); const it = e.target._plot; if (it) Plotly.newPlot(it[0], it[1], it[2], cfg); }
  }, { rootMargin: '600px' }) : null;
  for (const it of PLOTS) {
    if (io && !navigator.webdriver && !/HeadlessChrome/.test(navigator.userAgent)) { it[0]._plot = it; io.observe(it[0]); } else Plotly.newPlot(it[0], it[1], it[2], cfg);
  }
}

// ── 頁面 ────────────────────────────────────────────────────────────────────
async function getJSON(q) {
  const r = await fetch('/api/maneuver/story?' + new URLSearchParams(q));
  if (!r.ok) throw new Error(r.status + ' ' + (await r.text()));
  return r.json();
}

function applyUi() {
  document.documentElement.lang = { zh: 'zh-Hant', ja: 'ja', en: 'en' }[LANG];
  $('lang').value = LANG;
  $('h_title').textContent = u('title');
  $('b_back').textContent = u('back');
  $('b_back').href = '/maneuver/story?lang=' + LANG;
  $('b_back').style.display = CASE ? '' : 'none';
  $('b_tool').textContent = u('tool');
  $('b_tool').href = '/maneuver?lang=' + LANG;
  $('b_globe').textContent = u('globe');
}

function setUrl() {
  const q = new URLSearchParams();
  if (CASE) q.set('case', CASE);
  q.set('lang', LANG);
  history.replaceState(null, '', '/maneuver/story?' + q);
}

async function render() {
  applyUi();
  setUrl();
  const doc = $('doc');
  PLOTS.length = 0;
  LAST_H = '';
  doc.querySelectorAll('.js-plotly-plot').forEach(p => { try { Plotly.purge(p); } catch (e) { /* 忽略 */ } });
  doc.innerHTML = '';
  $('loading').style.display = '';
  $('loading').textContent = u('loading');
  try {
    if (!INDEX) INDEX = await getJSON({ case: 'index' });
    if (!CASE) renderLanding(doc);
    else {
      const d = await getJSON({ case: CASE, lang: LANG });
      const ent = INDEX.cases.find(c => c.case === CASE);
      document.title = (ent ? ent.title[LANG] : 'Case ' + CASE) + ' — StoryMap';
      doc.appendChild(el('div', 'snap', u(ent && ent.native ? 'native' : 'snap', { d: d.exported || INDEX.exported })));
      renderNodes(d.nodes, doc);
      const nav = el('div', 'nav2');
      const mk = (n, k) => { const a = el('a', 'btn', u(k)); a.href = `/maneuver/story?case=${n}&lang=${LANG}`; a.onclick = e => { e.preventDefault(); go(n); }; return a; };
      nav.appendChild(CASE > 1 ? mk(CASE - 1, 'prev') : el('span'));
      const back = el('a', 'btn', u('back')); back.href = '/maneuver/story?lang=' + LANG; back.onclick = e => { e.preventDefault(); go(null); };
      nav.appendChild(back);
      nav.appendChild(CASE < MAX_CASE ? mk(CASE + 1, 'next') : el('span'));
      doc.appendChild(nav);
    }
    $('loading').style.display = 'none';
    drawPlots();
  } catch (e) {
    $('loading').textContent = u('fail') + e.message;
  }
}

function renderLanding(doc) {
  const land = INDEX.cases.find(c => c.case === 0);
  document.title = u('title') + ' — SatDashboard';
  doc.appendChild(el('h1', null, inline(land ? land.title[LANG] : 'StoryMap', false)));
  if (land && land.subtitle[LANG]) doc.appendChild(el('div', 'cap md', md(land.subtitle[LANG], false)));
  doc.appendChild(el('div', 'snap', u('snap', { d: INDEX.exported })));
  const g = el('div', 'grid');
  for (const c of INDEX.cases) {
    if (!c.case) continue;
    const a = el('a', 'ccard');
    a.href = `/maneuver/story?case=${c.case}&lang=${LANG}`;
    a.onclick = e => { if (e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); go(c.case); };
    const st = (c.langs && c.langs[LANG]) || {};
    a.innerHTML = `<div class="no">${esc(u('caseno', { n: c.case }))}${st.status === 'partial' ? `<span class="badge">${esc(u('partial'))}</span>` : ''}</div>` +
      `<h3>${inline(c.title[LANG] || '', false)}</h3><p>${inline((c.subtitle[LANG] || '').replace(/\n+/g, ' '), false)}</p>`;
    g.appendChild(a);
  }
  doc.appendChild(g);
}

function go(n) {
  CASE = n;
  window.scrollTo(0, 0);
  render();
}

$('lang').onchange = () => { LANG = $('lang').value; localStorage.setItem('man_lang', LANG); INDEX && render(); };
render();
