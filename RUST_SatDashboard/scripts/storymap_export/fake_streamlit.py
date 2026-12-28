"""假的 streamlit 模組：把 StoryMap 案例的每個 st.* 呼叫依序錄成 JSON 文件樹（record and replay）。

用法：export_storymap.py 在 import／exec maneuver_app_2026December.py 之前呼叫 install()，
把本模組放進 sys.modules["streamlit"]。之後：
    root = fake.new_root()          # 開一份新文件
    render_storymap_case3()         # 所有 st.* 呼叫寫進 root
    doc = root.children             # JSON 可序列化的節點清單

節點格式（"t" 為型別）：
    {"t":"title"|"header"|"subheader"|"markdown"|"caption"|"text"|"code"|"latex", "s":str, "html":bool}
    {"t":"alert", "kind":"info"|"success"|"warning"|"error", "s":str}
    {"t":"metric", "label", "value", "delta", "delta_color"}
    {"t":"table", "cols":[...], "rows":[[...]], "styles":[[css...]]|null, "n_total":int, "static":bool}
    {"t":"plotly", "fig":{data,layout}, "h":int|null}
    {"t":"image", "src":dataURI, "caption", "width"}
    {"t":"video", "src":str, "local":bool}
    {"t":"divider"}
    {"t":"columns", "spec":[w...], "cols":[[nodes]...]}
    {"t":"container", "border":bool, "c":[nodes]}
    {"t":"expander", "label", "expanded", "c":[nodes]}
    {"t":"tabs", "labels":[...], "tabs":[[nodes]...]}
    {"t":"widget", "kind", "label", "value"}
    {"t":"json", "v":any}
    {"t":"export_error", "where", "msg"}
"""
from __future__ import annotations

import base64
import copy
import datetime as _dt
import functools
import io
import json
import math
import os
import pickle
import sys
import types

import numpy as np
import pandas as pd

MAX_TABLE_ROWS = 1500


class StopRender(Exception):
    """st.stop() 被呼叫。"""


# ── 格式化 ────────────────────────────────────────────────────────────────────

def _fmt_cell(v):
    """把 DataFrame 儲存格轉成 Streamlit 會顯示的樣子（字串或數字）。"""
    if v is None:
        return None
    if isinstance(v, (bool, np.bool_)):
        return bool(v)
    if isinstance(v, (int, np.integer)):
        return int(v)
    if isinstance(v, (float, np.floating)):
        f = float(v)
        if math.isnan(f):
            return None
        if math.isinf(f):
            return "∞" if f > 0 else "-∞"
        if f == 0:
            return 0
        a = abs(f)
        if a >= 1e15 or a < 1e-4:
            return f"{f:.4g}"
        s = f"{f:.4f}".rstrip("0").rstrip(".")
        return s
    if isinstance(v, pd.Timestamp):
        if v is pd.NaT:
            return None
        if v.hour == 0 and v.minute == 0 and v.second == 0 and v.microsecond == 0 and v.tzinfo is None:
            return v.strftime("%Y-%m-%d")
        return v.strftime("%Y-%m-%d %H:%M:%S")
    if isinstance(v, (_dt.datetime, _dt.date)):
        return v.isoformat(sep=" ") if isinstance(v, _dt.datetime) else v.isoformat()
    if isinstance(v, pd.Timedelta):
        return str(v)
    try:
        if pd.isna(v):
            return None
    except (TypeError, ValueError):
        pass
    if isinstance(v, (list, tuple, np.ndarray)):
        return str(list(v))
    return str(v)


def _col_label(c):
    if isinstance(c, tuple):
        return " · ".join(str(x) for x in c)
    return str(c)


def _table_node(data, hide_index=None, column_config=None, static=False, column_order=None):
    styles = None
    disp = None
    styler = None
    if hasattr(data, "data") and hasattr(data, "_compute") and hasattr(data, "ctx"):
        styler = data
        df = styler.data
        try:
            styler._compute()
            disp = styler._display_funcs
        except Exception:
            disp = None
    elif isinstance(data, pd.DataFrame):
        df = data
    elif isinstance(data, pd.Series):
        df = data.to_frame()
    elif isinstance(data, dict):
        try:
            df = pd.DataFrame(data)
        except ValueError:
            df = pd.DataFrame([data])
    elif isinstance(data, (list, tuple, np.ndarray)):
        df = pd.DataFrame(data)
    else:
        df = pd.DataFrame({"value": [data]})

    n_total = len(df)
    nrow = min(n_total, MAX_TABLE_ROWS)
    cc = column_config or {}
    col_idx = list(range(df.shape[1]))
    if column_order:
        pos = {str(c): i for i, c in enumerate(df.columns)}
        col_idx = [pos[str(c)] for c in column_order if str(c) in pos]
    # column_config：None 代表隱藏欄
    keep = []
    labels = []
    for j in col_idx:
        c = df.columns[j]
        conf = cc.get(c, cc.get(str(c), "__absent__")) if cc else "__absent__"
        if conf is None:
            continue
        lab = _col_label(c)
        if conf == "__absent__":
            pass
        elif isinstance(conf, str):
            lab = conf
        elif isinstance(conf, dict) and conf.get("label"):
            lab = str(conf["label"])
        keep.append(j)
        labels.append(lab)

    show_index = hide_index is not True and not (
        isinstance(df.index, pd.RangeIndex) and not static and hide_index is None)
    if static:
        show_index = not isinstance(df.index, pd.RangeIndex)
    if show_index:
        iname = df.index.name
        labels = [_col_label(iname) if iname is not None else ""] + labels

    rows = []
    sty_rows = []
    any_style = False
    ctx = styler.ctx if styler is not None else {}
    for r in range(nrow):
        row = []
        srow = []
        if show_index:
            row.append(_fmt_cell(df.index[r]))
            srow.append("")
        for j in keep:
            v = df.iat[r, j]
            if disp is not None:
                try:
                    cell = disp[(r, j)](v)
                    cell = None if cell in ("nan", "None", "NaN") else cell
                    if isinstance(cell, str) and cell.strip() == "" and v is not None:
                        cell = _fmt_cell(v)
                except Exception:
                    cell = _fmt_cell(v)
            else:
                cell = _fmt_cell(v)
            row.append(cell)
            css = ""
            if ctx:
                props = ctx.get((r, j))
                if props:
                    css = ";".join(f"{k}:{val}" for k, val in props)
                    any_style = True
            srow.append(css)
        rows.append(row)
        sty_rows.append(srow)
    node = {"t": "table", "cols": labels, "rows": rows, "n_total": n_total, "static": bool(static)}
    if any_style:
        node["styles"] = sty_rows
    return node


def _fig_to_dict(fig):
    try:
        import plotly.io as pio
        if hasattr(fig, "to_json"):
            return json.loads(fig.to_json())
        return json.loads(pio.to_json(fig))
    except Exception:
        import plotly
        return json.loads(json.dumps(fig, cls=plotly.utils.PlotlyJSONEncoder))


def _image_src(img):
    """路徑／bytes／numpy／PIL → data URI。"""
    try:
        from PIL import Image
    except Exception:  # pragma: no cover
        Image = None
    if isinstance(img, (str, os.PathLike)):
        p = str(img)
        if p.startswith(("http://", "https://", "data:")):
            return p
        with open(p, "rb") as f:
            raw = f.read()
        ext = os.path.splitext(p)[1].lower()
        mime = {".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".gif": "image/gif",
                ".svg": "image/svg+xml", ".webp": "image/webp"}.get(ext, "image/png")
        if Image is not None and mime == "image/png" and len(raw) > 400_000:
            # 大張 PNG 轉 JPEG（品質 85）縮小體積
            im = Image.open(io.BytesIO(raw)).convert("RGB")
            if im.width > 1800:
                im = im.resize((1800, int(im.height * 1800 / im.width)))
            b = io.BytesIO()
            im.save(b, format="JPEG", quality=85)
            raw, mime = b.getvalue(), "image/jpeg"
        return f"data:{mime};base64," + base64.b64encode(raw).decode()
    if isinstance(img, (bytes, bytearray)):
        return "data:image/png;base64," + base64.b64encode(bytes(img)).decode()
    if Image is not None:
        if isinstance(img, np.ndarray):
            a = img
            if a.dtype != np.uint8:
                a = (np.clip(a, 0, 1) * 255).astype(np.uint8)
            img = Image.fromarray(a)
        if hasattr(img, "save"):
            b = io.BytesIO()
            img.save(b, format="PNG")
            return "data:image/png;base64," + base64.b64encode(b.getvalue()).decode()
    return None


# ── 容器 / DeltaGenerator ─────────────────────────────────────────────────────

class _Stack:
    def __init__(self):
        self.items = []


_STACK = _Stack()


def _cur():
    return _STACK.items[-1]


class DG:
    """錄製用 DeltaGenerator：children 為本容器的節點清單。"""

    def __init__(self, children=None):
        self.children = children if children is not None else []

    # context manager
    def __enter__(self):
        _STACK.items.append(self)
        return self

    def __exit__(self, *exc):
        if _STACK.items and _STACK.items[-1] is self:
            _STACK.items.pop()
        return False

    def _add(self, node):
        self.children.append(node)
        return DG()  # 回傳一個「孤兒」DG（相當於元素本身；.empty() 等用法不常見）

    # ── 文字 ──
    def _txt(self, kind, body, unsafe_allow_html=False, **_k):
        return self._add({"t": kind, "s": "" if body is None else str(body), "html": bool(unsafe_allow_html)})

    def title(self, body, *a, **k):
        return self._txt("title", body)

    def header(self, body, *a, **k):
        return self._txt("header", body)

    def subheader(self, body, *a, **k):
        return self._txt("subheader", body)

    def markdown(self, body, unsafe_allow_html=False, *a, **k):
        return self._txt("markdown", body, unsafe_allow_html)

    def caption(self, body, unsafe_allow_html=False, *a, **k):
        return self._txt("caption", body, unsafe_allow_html)

    def text(self, body, *a, **k):
        return self._txt("text", body)

    def code(self, body, language=None, *a, **k):
        return self._add({"t": "code", "s": str(body), "lang": language})

    def latex(self, body, *a, **k):
        return self._txt("latex", body)

    def html(self, body, *a, **k):
        return self._txt("markdown", body, True)

    def divider(self, *a, **k):
        return self._add({"t": "divider"})

    def _alert(self, kind, body, icon=None, **_k):
        s = "" if body is None else str(body)
        if icon:
            s = f"{icon} {s}"
        return self._add({"t": "alert", "kind": kind, "s": s})

    def info(self, body, icon=None, **k):
        return self._alert("info", body, icon)

    def success(self, body, icon=None, **k):
        return self._alert("success", body, icon)

    def warning(self, body, icon=None, **k):
        return self._alert("warning", body, icon)

    def error(self, body, icon=None, **k):
        return self._alert("error", body, icon)

    def exception(self, e, **k):
        return self._alert("error", repr(e))

    def toast(self, body, *a, **k):
        return DG()

    def metric(self, label, value, delta=None, delta_color="normal", help=None, **k):
        return self._add({"t": "metric", "label": str(label), "value": _fmt_cell(value) if value is not None else "—",
                          "delta": None if delta is None else str(delta), "delta_color": delta_color})

    def json(self, body, **k):
        try:
            v = json.loads(json.dumps(body, default=str))
        except Exception:
            v = str(body)
        return self._add({"t": "json", "v": v})

    def write(self, *args, unsafe_allow_html=False, **k):
        for a in args:
            if isinstance(a, str):
                self.markdown(a, unsafe_allow_html=unsafe_allow_html)
            elif isinstance(a, (pd.DataFrame, pd.Series)) or (hasattr(a, "data") and hasattr(a, "ctx")):
                self.dataframe(a)
            elif hasattr(a, "to_plotly_json"):
                self.plotly_chart(a)
            elif isinstance(a, (dict, list)):
                self.json(a)
            elif isinstance(a, BaseException):
                self.exception(a)
            else:
                self.markdown(str(a))
        return DG()

    # ── 資料 ──
    def dataframe(self, data=None, width=None, height=None, use_container_width=None, hide_index=None,
                  column_config=None, column_order=None, **k):
        if data is None:
            return DG()
        return self._add(_table_node(data, hide_index=hide_index, column_config=column_config,
                                     column_order=column_order))

    def data_editor(self, data=None, **k):
        self.dataframe(data, **{kk: v for kk, v in k.items() if kk in ("hide_index", "column_config")})
        return data

    def table(self, data=None, **k):
        if data is None:
            return DG()
        return self._add(_table_node(data, static=True))

    def plotly_chart(self, fig, use_container_width=None, *a, **k):
        d = _fig_to_dict(fig)
        h = None
        try:
            h = d.get("layout", {}).get("height")
        except Exception:
            pass
        return self._add({"t": "plotly", "fig": d, "h": h})

    def _simple_chart(self, kind, data, x=None, y=None, **k):
        import plotly.graph_objects as go
        fig = go.Figure()
        if isinstance(data, pd.Series):
            data = data.to_frame()
        if not isinstance(data, pd.DataFrame):
            data = pd.DataFrame(data)
        df = data
        if x is not None:
            df = df.set_index(x)
        cols = [y] if isinstance(y, str) else (list(y) if y is not None else list(df.columns))
        xs = [str(v) if not isinstance(v, (int, float, np.integer, np.floating)) else v for v in df.index]
        for c in cols:
            vals = df[c].tolist()
            if kind == "bar":
                fig.add_trace(go.Bar(x=xs, y=vals, name=str(c)))
            else:
                fig.add_trace(go.Scatter(x=xs, y=vals, name=str(c), mode="lines",
                                         fill="tozeroy" if kind == "area" else None))
        fig.update_layout(height=k.get("height") or 380, showlegend=len(cols) > 1,
                          margin=dict(l=40, r=20, t=30, b=60))
        return self.plotly_chart(fig)

    def bar_chart(self, data=None, x=None, y=None, **k):
        return self._simple_chart("bar", data, x, y, **k)

    def line_chart(self, data=None, x=None, y=None, **k):
        return self._simple_chart("line", data, x, y, **k)

    def area_chart(self, data=None, x=None, y=None, **k):
        return self._simple_chart("area", data, x, y, **k)

    def pyplot(self, fig=None, *a, **k):
        import matplotlib.pyplot as plt
        if fig is None:
            fig = plt.gcf()
        b = io.BytesIO()
        fig.savefig(b, format="png", dpi=110, bbox_inches="tight")
        src = "data:image/png;base64," + base64.b64encode(b.getvalue()).decode()
        return self._add({"t": "image", "src": src, "caption": None, "width": None})

    def image(self, image, caption=None, width=None, use_container_width=None, use_column_width=None, **k):
        imgs = image if isinstance(image, list) else [image]
        caps = caption if isinstance(caption, list) else [caption] * len(imgs)
        for im, cap in zip(imgs, caps):
            try:
                src = _image_src(im)
            except Exception as e:
                self._add({"t": "export_error", "where": "image", "msg": repr(e)})
                continue
            self._add({"t": "image", "src": src, "caption": cap, "width": width if isinstance(width, int) else None})
        return DG()

    def video(self, data, *a, **k):
        s = str(data)
        local = not s.startswith(("http://", "https://"))
        return self._add({"t": "video", "src": os.path.basename(s) if local else s, "local": local})

    def audio(self, data, *a, **k):
        return self._add({"t": "widget", "kind": "audio", "label": "audio", "value": None})

    # ── 版面 ──
    def columns(self, spec, *a, **k):
        if isinstance(spec, int):
            w = [1] * spec
        else:
            w = [float(x) for x in spec]
        cols = [DG() for _ in w]
        self.children.append({"t": "columns", "spec": w, "cols": [c.children for c in cols]})
        return cols

    def container(self, border=None, height=None, **k):
        c = DG()
        self.children.append({"t": "container", "border": bool(border), "c": c.children})
        return c

    def expander(self, label, expanded=False, **k):
        c = DG()
        self.children.append({"t": "expander", "label": str(label), "expanded": bool(expanded), "c": c.children})
        return c

    def popover(self, label, **k):
        return self.expander(label)

    def tabs(self, labels, **k):
        tabs = [DG() for _ in labels]
        self.children.append({"t": "tabs", "labels": [str(x) for x in labels], "tabs": [x.children for x in tabs]})
        return tabs

    def form(self, key=None, **k):
        c = DG()
        self.children.append({"t": "container", "border": True, "c": c.children})
        return c

    def empty(self):
        c = DG()
        self.children.append({"t": "container", "border": False, "c": c.children})
        return c

    def status(self, label="", **k):
        return self.expander(label)

    def spinner(self, *a, **k):
        return _Null()

    def progress(self, *a, **k):
        return DG()

    # ── 控制項：回傳預設值，並錄下一個 widget 註記 ──
    def _widget(self, kind, label, value, key=None):
        if key is not None:
            SESSION_STATE.setdefault(key, value)
            value = SESSION_STATE.get(key, value)
        if not (kind == "button" and key is not None and str(key).startswith(("back_from", "enter_case"))):
            self._add({"t": "widget", "kind": kind, "label": str(label), "value": _jsonable(value)})
        return value

    def button(self, label, key=None, **k):
        if not (key is not None and str(key).startswith(("back_from", "enter_case"))):
            self._add({"t": "widget", "kind": "button", "label": str(label), "value": None})
        return False

    def form_submit_button(self, label="Submit", **k):
        self._widget("button", label, None)
        return False

    def link_button(self, label, url, **k):
        return self._add({"t": "markdown", "s": f"[{label}]({url})", "html": False})

    def download_button(self, label, data=None, file_name=None, **k):
        self._widget("download", label, file_name)
        return False

    def checkbox(self, label, value=False, key=None, **k):
        return self._widget("checkbox", label, bool(value), key)

    def toggle(self, label, value=False, key=None, **k):
        return self._widget("toggle", label, bool(value), key)

    def radio(self, label, options, index=0, key=None, format_func=str, **k):
        opts = list(options)
        v = opts[index] if opts and index is not None else None
        self._widget_opts("radio", label, v, opts, format_func, key)
        return SESSION_STATE.get(key, v) if key else v

    def selectbox(self, label, options, index=0, key=None, format_func=str, **k):
        opts = list(options)
        v = opts[index] if opts and index is not None else None
        self._widget_opts("selectbox", label, v, opts, format_func, key)
        return SESSION_STATE.get(key, v) if key else v

    def _widget_opts(self, kind, label, v, opts, format_func, key):
        if key is not None:
            SESSION_STATE.setdefault(key, v)
            v = SESSION_STATE.get(key, v)
        try:
            shown = format_func(v)
        except Exception:
            shown = v
        try:
            opt_s = [str(format_func(o)) for o in opts][:30]
        except Exception:
            opt_s = [str(o) for o in opts][:30]
        self._add({"t": "widget", "kind": kind, "label": str(label), "value": _jsonable(shown), "options": opt_s})

    def multiselect(self, label, options, default=None, key=None, **k):
        v = list(default) if default is not None else []
        return self._widget("multiselect", label, v, key)

    def select_slider(self, label, options=(), value=None, key=None, **k):
        opts = list(options)
        if value is None:
            value = opts[0] if opts else None
        return self._widget("select_slider", label, value, key)

    def slider(self, label, min_value=None, max_value=None, value=None, step=None, key=None, **k):
        if value is None:
            value = min_value if min_value is not None else 0
        return self._widget("slider", label, value, key)

    def number_input(self, label, min_value=None, max_value=None, value="min", step=None, key=None, **k):
        if value == "min" or value is None:
            value = min_value if min_value is not None else 0.0
        return self._widget("number_input", label, value, key)

    def text_input(self, label, value="", key=None, **k):
        return self._widget("text_input", label, value or "", key)

    def text_area(self, label, value="", key=None, **k):
        return self._widget("text_area", label, value or "", key)

    def date_input(self, label, value=None, key=None, **k):
        return self._widget("date_input", label, value or _dt.date.today(), key)

    def time_input(self, label, value=None, key=None, **k):
        return self._widget("time_input", label, value, key)

    def file_uploader(self, label, *a, key=None, **k):
        self._widget("file_uploader", label, None)
        return None

    def chat_input(self, *a, **k):
        return None

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)

        def _unknown(*a, **k):
            self._add({"t": "export_error", "where": f"st.{name}", "msg": "unsupported call (not recorded)"})
            return DG()
        return _unknown


def _jsonable(v):
    if isinstance(v, (str, int, float, bool)) or v is None:
        return v
    if isinstance(v, (np.integer,)):
        return int(v)
    if isinstance(v, (np.floating,)):
        return float(v)
    return str(v)


class _Null:
    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


class SessionState(dict):
    def __getattr__(self, k):
        try:
            return self[k]
        except KeyError:
            raise AttributeError(k)

    def __setattr__(self, k, v):
        self[k] = v

    def __delattr__(self, k):
        self.pop(k, None)


SESSION_STATE = SessionState()


# ── cache 裝飾器（依參數記憶結果，三語共用一次載入） ─────────────────────────

def _key(args, kwargs):
    try:
        return pickle.dumps((args, sorted(kwargs.items())))
    except Exception:
        return repr((args, sorted(kwargs.items()))).encode()


def _make_cache(copy_result):
    def deco_factory(func=None, **opts):
        def deco(f):
            store = {}

            @functools.wraps(f)
            def wrapper(*args, **kwargs):
                k = _key(args, kwargs)
                if k not in store:
                    store[k] = f(*args, **kwargs)
                v = store[k]
                if copy_result:
                    try:
                        return copy.deepcopy(v)
                    except Exception:
                        return v
                return v

            wrapper.clear = store.clear
            return wrapper

        if func is not None and callable(func):
            return deco(func)
        return deco

    deco_factory.clear = lambda: None
    return deco_factory


class _ColumnConfig:
    def __getattr__(self, name):
        def mk(label=None, *a, **k):
            d = dict(k)
            d["label"] = label
            d["_type"] = name
            return d
        return mk


# ── 模組安裝 ─────────────────────────────────────────────────────────────────

ROOT = DG()


def new_root():
    global ROOT
    ROOT = DG()
    _STACK.items[:] = [ROOT]
    return ROOT


def reset_session(lang):
    SESSION_STATE.clear()
    SESSION_STATE["app_lang"] = lang


def install():
    mod = types.ModuleType("streamlit")
    mod.__file__ = __file__
    new_root()

    def bind(name):
        def f(*a, **k):
            return getattr(_cur(), name)(*a, **k)
        f.__name__ = name
        return f

    for name in [n for n in dir(DG) if not n.startswith("_")]:
        setattr(mod, name, bind(name))
    mod.session_state = SESSION_STATE
    mod.query_params = {}
    mod.cache_data = _make_cache(True)
    mod.cache_resource = _make_cache(False)
    mod.experimental_memo = mod.cache_data
    mod.column_config = _ColumnConfig()
    mod.sidebar = DG()  # 側欄內容不錄
    mod.set_page_config = lambda *a, **k: None
    mod.rerun = lambda *a, **k: None
    mod.experimental_rerun = mod.rerun

    def _stop():
        raise StopRender()
    mod.stop = _stop
    mod.fragment = lambda func=None, **k: (func if callable(func) else (lambda f: f))
    mod.dialog = lambda *a, **k: (lambda f: f)

    def __getattr__(name):
        def _unknown(*a, **k):
            _cur()._add({"t": "export_error", "where": f"st.{name}", "msg": "unsupported call (not recorded)"})
            return DG()
        return _unknown
    mod.__getattr__ = __getattr__

    comps = types.ModuleType("streamlit.components")
    v1 = types.ModuleType("streamlit.components.v1")
    v1.html = lambda html, **k: _cur()._add({"t": "markdown", "s": html, "html": True})
    v1.iframe = lambda src, **k: _cur()._add({"t": "video", "src": src, "local": False})
    comps.v1 = v1
    mod.components = comps
    sys.modules["streamlit"] = mod
    sys.modules["streamlit.components"] = comps
    sys.modules["streamlit.components.v1"] = v1
    return mod
