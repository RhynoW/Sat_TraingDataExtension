/* Rust 單機版：啟動時的 AGI 星曆提示（src/stkdata.rs /api/stkdata/notice、/api/stkdata/source）
 * - 每次程式啟動後，第一次開啟頁面時跳出對話框：AGI DataUpdate 檢查結果、目前 TLE 來源、AGI 與資料庫的 TLE 資料年齡
 * - 提醒 AGI 資料可能落後最新 TLE；可直接切換 TLE 來源（發布的資料庫＝預設／AGI 星曆，需編輯者以上）
 * - 同一次啟動只提示一次（localStorage 記住啟動代號）；地球儀（standalone_ext.js 載入）、過頂預報、STK 資料更新頁共用 */
(function () {
  'use strict';
  if (window.__agiNotice) return;
  window.__agiNotice = true;
  var KEY = 'sd_agi_notice_boot';
  var box = null, polls = 0;

  function esc(s) { return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]; }); }
  function get() { return fetch('/api/stkdata/notice', { credentials: 'same-origin' }).then(function (r) { if (!r.ok) throw new Error(r.status); return r.json(); }); }
  function hrs(a) { return a && a.median_h != null ? '中位數 ' + fmtH(a.median_h) + '（90% 在 ' + fmtH(a.p90_h) + ' 內，' + a.n.toLocaleString() + ' 顆）' : '—'; }
  function fmtH(h) { return h < 48 ? h.toFixed(1) + ' 小時' : (h / 24).toFixed(1) + ' 天'; }
  function t(iso) { return iso ? String(iso).replace('T', ' ').replace('Z', '').slice(0, 16) + ' UTC' : ''; }

  function render(j) {
    if (!box) {
      box = document.createElement('div');
      box.id = 'agi-notice';
      box.style.cssText = 'position:fixed;inset:0;z-index:100000;background:rgba(0,0,0,.55);display:flex;align-items:center;justify-content:center;font-family:"Segoe UI","Microsoft JhengHei",sans-serif';
      document.body.appendChild(box);
    }
    var agi = j.agi, db = j.db || {};
    var lag = agi && agi.age && db.age && agi.age.median_h != null && db.age.median_h != null ? agi.age.median_h - db.age.median_h : null;
    var st = !j.ready ? '<span style="color:#58a6ff">正在檢查 AGI 是否有新版…</span>'
      : '<span style="color:' + (j.error ? '#f85149' : '#3fb950') + '">' + esc(j.message || '已檢查') + '</span>';
    var isAgi = j.tle_source === 'agi';
    box.innerHTML = '<div role="dialog" aria-modal="true" aria-labelledby="agi-n-t" style="background:#161b22;color:#c9d1d9;border:1px solid #30363d;border-radius:10px;max-width:620px;width:92%;padding:18px 20px;font-size:13.5px;line-height:1.6;box-shadow:0 10px 40px rgba(0,0,0,.6)">' +
      '<div id="agi-n-t" style="font-size:16px;font-weight:600;color:#e6edf3;margin-bottom:8px">🛰 星曆資料來源（AGI DataUpdate 檢查）</div>' +
      '<div>檢查結果：' + st + (j.last_check ? '<span style="color:#8b949e">（' + esc(t(j.last_check)) + '）</span>' : '') + '</div>' +
      '<table style="margin:10px 0;border-collapse:collapse;font-size:13px;width:100%">' +
      '<tr><td style="padding:3px 8px 3px 0;color:#8b949e;white-space:nowrap">目前使用</td><td><b style="color:#e6edf3">' + esc(j.label) + '</b></td></tr>' +
      '<tr><td style="padding:3px 8px 3px 0;color:#8b949e;white-space:nowrap">AGI 星曆</td><td>' + (agi ? esc(agi.id) + (agi.pinned ? '（已指定）' : '（最新）') + (agi.last_modified ? '，AGI 發布 ' + esc(t(agi.last_modified)) : '') + '<br>TLE 資料年齡：' + hrs(agi.age) : '尚未下載任何版本') + '</td></tr>' +
      '<tr><td style="padding:3px 8px 3px 0;color:#8b949e;white-space:nowrap">發布的資料庫</td><td>TLE 資料年齡：' + hrs(db.age) + '</td></tr></table>' +
      '<div style="background:#2d2208;border:1px solid #9e6a03;color:#e3b341;border-radius:6px;padding:8px 10px;margin:8px 0">⚠ AGI 星曆由 AGI 每天打包發布一次，內容<b>可能落後最新的 TLE 資料</b>' +
      (lag != null && lag > 1 ? '（目前中位數比資料庫舊約 ' + fmtH(lag) + '）' : '') + '。過頂時間要求精確時，建議使用發布的資料庫並保持更新；與 STK 比對時，可用過頂預報的「TLE（STK 匯入用）」讓兩邊使用同一組 TLE。</div>' +
      '<div style="margin:10px 0 4px">TLE 來源：' +
      '<label style="margin-right:14px"><input type="radio" name="agi-src" value="db"' + (isAgi ? '' : ' checked') + '> 發布的資料庫（預設）</label>' +
      '<label><input type="radio" name="agi-src" value="agi"' + (isAgi ? ' checked' : '') + (agi ? '' : ' disabled') + '> AGI 星曆' + (agi ? '（' + esc(agi.id) + '）' : '') + '</label></div>' +
      '<div id="agi-n-msg" style="min-height:20px;font-size:12.5px"></div>' +
      '<div style="display:flex;gap:8px;justify-content:flex-end;align-items:center;margin-top:8px">' +
      '<a href="/stkdata" style="color:#58a6ff;font-size:12.5px;margin-right:auto">STK 資料更新頁</a>' +
      '<button id="agi-n-apply" style="font:inherit;font-size:13px;padding:5px 12px;border-radius:6px;border:1px solid #30363d;background:#21262d;color:#58a6ff;cursor:pointer">套用來源</button>' +
      '<button id="agi-n-ok" style="font:inherit;font-size:13px;padding:5px 14px;border-radius:6px;border:1px solid #2ea043;background:#238636;color:#fff;cursor:pointer">確定</button></div></div>';
    document.getElementById('agi-n-ok').onclick = close;
    document.getElementById('agi-n-apply').onclick = apply;
    document.getElementById('agi-n-ok').focus();
    box.__boot = j.boot;
  }
  function close() {
    if (box && box.__boot) try { localStorage.setItem(KEY, box.__boot); } catch (e) { }
    if (box) box.remove();
    box = null;
    document.removeEventListener('keydown', onKey);
  }
  function onKey(e) { if (e.key === 'Escape') close(); }
  function msg(text, ok) { var el = document.getElementById('agi-n-msg'); if (el) { el.textContent = text; el.style.color = ok ? '#3fb950' : '#f85149'; } }
  function apply() {
    var sel = document.querySelector('input[name="agi-src"]:checked');
    if (!sel) return;
    var b = document.getElementById('agi-n-apply');
    b.disabled = true;
    msg('切換中，重建衛星索引…', true);
    fetch('/api/stkdata/source', { method: 'PUT', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ source: sel.value }) })
      .then(function (r) { return r.json().catch(function () { return {}; }).then(function (j) { if (!r.ok) throw new Error(j.error || ('HTTP ' + r.status)); return j; }); })
      .then(function (j) { msg('已改用' + j.label + '（' + j.sats.toLocaleString() + ' 顆）；重新整理頁面後生效', true); setTimeout(function () { get().then(function (n) { var keep = document.getElementById('agi-n-msg').textContent; render(n); msg(keep, true); }); }, 300); })
      .catch(function (e) { msg(e.message); b.disabled = false; });
  }
  function poll() {
    get().then(function (j) {
      var seen = null;
      try { seen = localStorage.getItem(KEY); } catch (e) { }
      if (seen === j.boot) return;
      if (!box) document.addEventListener('keydown', onKey);
      render(j);
      // 啟動檢查尚未完成：每 2 秒更新，最多約 2 分鐘
      if (!j.ready && polls++ < 60) setTimeout(function () { if (box) poll(); }, 2000);
    }).catch(function () { /* 未登入或舊版伺服器：不提示 */ });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', function () { setTimeout(poll, 600); });
  else setTimeout(poll, 600);
})();
