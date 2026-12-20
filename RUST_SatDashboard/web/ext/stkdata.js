/* STK 資料更新頁（src/stkdata.rs）：DataUpdate.zip 分日版本管理 */
(function () {
  'use strict';
  var TIMER = null, LOADED = false, SRC_TOUCHED = false;
  function $(id) { return document.getElementById(id); }
  function esc(s) { return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]; }); }
  function msg(id, t, ok) { var el = $(id); el.textContent = t || ''; el.className = 'msg ' + (ok ? 'ok' : 'bad'); }
  function api(method, url, body) {
    var o = { method: method, headers: {} };
    if (body !== undefined) { o.body = JSON.stringify(body); o.headers['Content-Type'] = 'application/json'; }
    return fetch(url, o).then(function (r) {
      if (r.status === 401) { location.href = '/login?next=/stkdata'; throw new Error('請先登入'); }
      return r.json().catch(function () { return {}; }).then(function (j) { if (!r.ok) throw new Error(j.error || ('HTTP ' + r.status)); return j; });
    });
  }
  function t(iso) { return iso ? String(iso).replace('T', ' ').replace('Z', '').slice(0, 16) : ''; }
  function mb(n) { return (n / 1048576).toFixed(1) + ' MB'; }

  function render(j) {
    var s = j.status || {};
    if (!LOADED) {
      $('s-url').value = j.settings.url === j.default_url ? '' : j.settings.url;
      $('s-keep').value = j.settings.keep;
      $('s-auto').checked = !!j.settings.auto;
      $('cli-note').style.display = j.auto_disabled_by_cli ? '' : 'none';
      LOADED = true;
    }
    $('dir').textContent = j.dir;
    if (!SRC_TOUCHED) document.querySelectorAll('input[name="tle-src"]').forEach(function (r) { r.checked = r.value === (j.tle_source || 'db'); });
    var agiR = document.querySelector('input[name="tle-src"][value="agi"]');
    if (agiR) agiR.disabled = !j.current;
    $('btn-check').disabled = !!s.checking;
    if (s.message) msg('st-msg', s.message, !s.error); else msg('st-msg', '');
    $('bar').style.display = s.checking && s.total ? '' : 'none';
    $('prog').style.width = s.total ? Math.min(100, s.done / s.total * 100).toFixed(1) + '%' : '0';
    $('st-info').textContent = '來源：' + j.settings.url + (s.last_check ? '　上次檢查：' + t(s.last_check) + ' UTC' : '') + '　共 ' + j.versions.length + ' 版';
    $('cur-id').textContent = j.current || '（尚無版本）';
    $('cur-mode').textContent = !j.current ? '' : j.pinned ? '已指定' : (j.pin_missing ? '指定的版本已不存在，暫用最新版' : '自動使用最新版');
    $('btn-unpin').style.display = j.settings.pinned ? '' : 'none';
    $('cur-url').value = location.origin + '/api/stkdata/current/DataUpdate.zip';
    document.querySelector('#vt tbody').innerHTML = j.versions.map(function (v) {
      var on = v.id === j.current;
      return '<tr' + (on ? ' class="on"' : '') + '><td><b>' + esc(v.id) + '</b>' + (on ? '<span class="tag">使用中</span>' : '') + '</td><td>' + esc(t(v.last_modified)) + '</td><td class="num">' + mb(v.size) +
        '</td><td class="mono" title="' + esc(v.sha256) + '">' + esc(v.sha256.slice(0, 16)) + '…</td><td class="' + (v.sha_verified ? 'yes">✓ 相符' : 'no">未提供') +
        '</td><td>' + esc(t(v.downloaded_at)) + '</td><td><a class="btn" href="/api/stkdata/files/' + encodeURIComponent(v.id) + '/DataUpdate.zip">⬇ 下載</a> ' +
        (on && j.pinned ? '' : '<button data-pin="' + esc(v.id) + '">設為使用中</button> ') +
        '<button class="dan" data-del="' + esc(v.id) + '">刪除</button></td></tr>';
    }).join('') || '<tr><td colspan="7" class="muted">尚未保存任何版本，按「立即檢查」下載目前版本</td></tr>';
    clearTimeout(TIMER);
    TIMER = setTimeout(load, s.checking ? 1000 : 15000);
  }
  function load() { return api('GET', '/api/stkdata').then(render).catch(function (e) { msg('st-msg', e.message); }); }

  $('btn-check').onclick = function () {
    $('btn-check').disabled = true;
    api('POST', '/api/stkdata/check').then(function () { setTimeout(load, 400); }).catch(function (e) { msg('st-msg', e.message); $('btn-check').disabled = false; });
  };
  $('btn-save').onclick = function () {
    api('PUT', '/api/stkdata/settings', { url: $('s-url').value.trim(), keep: parseInt($('s-keep').value, 10), auto: $('s-auto').checked })
      .then(function (j) { msg('save-msg', '已儲存' + (j.removed ? '，刪除較舊 ' + j.removed + ' 版' : ''), true); LOADED = false; load(); })
      .catch(function (e) { msg('save-msg', e.message); });
  };
  document.querySelectorAll('input[name="tle-src"]').forEach(function (r) { r.addEventListener('change', function () { SRC_TOUCHED = true; }); });
  $('btn-src').onclick = function () {
    var sel = document.querySelector('input[name="tle-src"]:checked');
    if (!sel) return;
    $('btn-src').disabled = true;
    msg('src-msg', '切換中，重建衛星索引…', true);
    api('PUT', '/api/stkdata/source', { source: sel.value })
      .then(function (j) { msg('src-msg', '已改用' + j.label + '（' + j.sats.toLocaleString() + ' 顆）', true); SRC_TOUCHED = false; load(); })
      .catch(function (e) { msg('src-msg', e.message); })
      .then(function () { $('btn-src').disabled = false; });
  };
  function pin(id) {
    api('PUT', '/api/stkdata/pin', { id: id })
      .then(function (j) { msg('pin-msg', j.pinned ? '已指定使用 ' + j.pinned : '已改回自動使用最新版' + (j.current ? '（' + j.current + '）' : ''), true); load(); })
      .catch(function (e) { msg('pin-msg', e.message); });
  }
  $('btn-unpin').onclick = function () { pin(null); };
  $('btn-copy').onclick = function () {
    var el = $('cur-url'); el.select();
    (navigator.clipboard ? navigator.clipboard.writeText(el.value) : Promise.reject()).then(function () { msg('pin-msg', '已複製網址', true); }, function () { document.execCommand('copy'); msg('pin-msg', '已複製網址', true); });
  };
  document.querySelector('#vt tbody').addEventListener('click', function (ev) {
    var pid = ev.target.getAttribute && ev.target.getAttribute('data-pin');
    if (pid) { pin(pid); return; }
    var id = ev.target.getAttribute && ev.target.getAttribute('data-del');
    if (!id || !confirm('刪除 ' + id + ' 版？')) return;
    api('DELETE', '/api/stkdata/files/' + encodeURIComponent(id)).then(load).catch(function (e) { msg('st-msg', e.message); });
  });
  load();
})();
