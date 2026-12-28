//! NRLMSIS 2.1 大氣模式（Emmert et al. 2022）之 Rust 移植，對照 pymsis 0.13.0 `version=2.1`。
//!
//! 逐行對照 NRL 發行之 Fortran 原始碼（nrlmsis2.1.tar.gz：msis_constants / msis_init / msis_gfn /
//! msis_tfn / msis_dfn / msis_calc / msis_utils）與 pymsis 包裝 `src/wrappers/msis2.F90`
//! （pyinitswitch / pymsiscalc）。參數檔 `config/maneuver/msis21.parm` 為 pymsis 內附 `msis21.parm`
//! 原檔（與 NRL 發行檔逐位元組相同），以 include_bytes! 內嵌。
//!
//! 精度：msis_constants 以 `#ifdef DBLE` 決定 `rp`，pymsis 的 meson 建置未定義 DBLE，故 `rp = 4`
//! （單精度）；pymsis 也先把輸入轉成 float32（msis.py `create_input` 的 `dtype=np.float32`），輸出亦為
//! float32。本移植因此全程以 f32 計算、運算順序與 Fortran 相同，只有 alt2gph 依原碼用 f64。
//! pymsis 在本機以 LLVM flang -O0 編譯：`dot_product` 走 flang 執行期函式庫，real(4) 以倍精度累加
//! 後再捨入（`dot`）；`matmul` 以單精度累加（`vecmat`）。
//!
//! 與 Fortran 版的差異：Fortran 以 SAVE 快取上一次呼叫的中間量，本移植為純函式、每次全部重算；
//! 快取只在輸入相同時重用相同數值，結果不變。pymsis 0.13 修正 `dn(1) = dot_product(dn(2:),masswgt(2:))`
//! （原碼含未初始化的 dn(1)），並把缺值 9.999e-38 轉成 NaN，這裡照做。

use std::sync::OnceLock;

/// msis21.parm：512 × 131 個 little-endian f64，Fortran 行優先（每個垂直參數一欄 512 個）
static PARM_BYTES: &[u8] = include_bytes!("../../config/maneuver/msis21.parm");

// ── 維度與基底函數索引（msis_constants） ───────────────────────────────────
const MAXNBF: usize = 512;
const NVERTPARM: usize = 131;
const ND: usize = 27;
const NL: usize = ND - 4; // 23
const NLS: usize = 9;
const IZFX: usize = 14;
const IZAX: usize = 17;
const ITEX: usize = NL;
const ITGB0: usize = NL - 1;
const ITB0: usize = NL - 2;
const NDO1: usize = 13;
const NSPLO1: usize = NDO1 - 5;
const NDNO: usize = 13;
const NSPLNO: usize = NDNO - 5;
const CTIDE: usize = 35;
const CSPW: usize = 185;
const CSFX: usize = 295;
const CEXTRA: usize = 300;
const MBF: usize = 383;
const CNONLIN: usize = MBF + 1;
const CSFXMOD: usize = CNONLIN;
const NSFX: usize = 5;
const NSFXMOD: usize = 5;
const CMAG: usize = CSFXMOD + NSFXMOD; // 389
const NMAG: usize = 54;
const CUT: usize = CMAG + NMAG; // 443
const NUT: usize = 12;

// 各物種參數子集在參數檔的起始欄（TN、PR、N2、O2、O1、HE、H1、AR、N1、OA、NO 依序）
const COL_TN: usize = 0;
const COL_N2: usize = 25;
const COL_O2: usize = 35;
const COL_O1: usize = 45;
const COL_HE: usize = 63;
const COL_H1: usize = 73;
const COL_AR: usize = 83;
const COL_N1: usize = 93;
const COL_OA: usize = 103;
const COL_NO: usize = 113;

// ── 單精度常數（Fortran 字面值，由 f32 直接解析，與 flang 編譯期摺疊一致） ────────
const PI: f32 = std::f32::consts::PI;
const KB: f32 = 1.380649e-23;
const NA: f32 = 6.02214076e23;
const G0: f32 = 9.80665;
const LNP0: f32 = 11.515614;
const ZETAF: f32 = 70.0;
const ZETAB: f32 = 122.5;
const ZETAA: f32 = 85.0;
const ZETAGAMMA: f32 = 100.0;
const DMISSING: f32 = 9.999e-38;
const TOA: f32 = 4000.0;

const NODES_TN: [f32; 30] = [
    -15., -10., -5., 0., 5., 10., 15., 20., 25., 30., 35., 40., 45., 50., 55., 60., 65., 70., 75., 80., 85., 92.5,
    102.5, 112.5, 122.5, 132.5, 142.5, 152.5, 162.5, 172.5,
];
const NODES_O1: [f32; 14] = [35., 40., 45., 50., 55., 60., 65., 70., 75., 80., 85., 92.5, 102.5, 112.5];
const NODES_NO: [f32; 14] = [47.5, 55., 62.5, 70., 77.5, 85., 92.5, 100., 107.5, 115., 122.5, 130., 137.5, 145.];

// C2 連續矩陣（Fortran reshape 為行優先：C2TN[i][j] = c2tn(i+1, j+1)）
const C2TN: [[f32; 3]; 3] = [
    [1.0, 1.0, 1.0],
    [-10.0, 0.0, 10.0],
    [33.333333333333336, -16.666666666666668, 33.333333333333336],
];
const C1O1: [[f32; 2]; 2] = [[1.75, -1.624999900076852], [-2.916666573405061, 21.458332647194382]];
const C1O1ADJ: [f32; 2] = [0.257142857142857, -0.102857142686844];
const C1NO: [[f32; 2]; 2] = [[1.5, 0.0], [-3.75, 15.0]];
const C1NOADJ: [f32; 2] = [0.166666666666667, -0.066666666666667];
const S5ZETAB: [f32; 4] = [0.041666666666667, 0.458333333333333, 0.458333333333333, 0.041666666666667];
const S6ZETAB: [f32; 5] = [0.008771929824561, 0.216228070175439, 0.550000000000000, 0.216666666666667, 0.008333333333333];
const WGHTAXDZ: [f32; 3] = [-0.102857142857, 0.0495238095238, 0.053333333333];
const S4ZETAA: [f32; 3] = [0.257142857142857, 0.653968253968254, 0.088888888888889];
const S5ZETAA: [f32; 4] = [0.085714285714286, 0.587590187590188, 0.313020313020313, 0.013675213675214];
const S6ZETAA: [f32; 5] = [0.023376623376623, 0.378732378732379, 0.500743700743701, 0.095538448479625, 0.001608848667672];
const S4ZETAF: [f32; 3] = [0.166666666666667, 0.666666666666667, 0.166666666666667];
const S5ZETAF: [f32; 4] = [0.041666666666667, 0.458333333333333, 0.458333333333333, 0.041666666666667];
const S5ZETA0: [f32; 3] = [0.458333333333333, 0.458333333333333, 0.041666666666667];

/// 執行期才能算出的衍生常數（Fortran 為編譯期摺疊，同樣以 f32 逐步運算）
struct Consts {
    deg2rad: f32,
    doy2rad: f32,
    lst2rad: f32,
    tanh1: f32,
    specmass: [f32; 10],
    mbar: f32,
    lnvmr: [f32; 10],
    g0divkb: f32,
    mbarg0divkb: f32,
    hgamma: f32,
    hoa: f32,
    wbeta: [f32; NL + 1],
    wgamma: [f32; NL + 1],
    pi2_6: f32,
}

impl Consts {
    fn new() -> Self {
        let kgmol = 1.0e3f32 * NA;
        let m = [0.0f32, 28.0134, 31.9988, 31.9988 / 2.0, 4.0, 1.0, 39.948, 28.0134 / 2.0, 31.9988 / 2.0, (28.0134 + 31.9988) / 2.0];
        let vmr = [1.0f32, 0.780848, 0.209390, 1.0, 0.0000052, 1.0, 0.009332, 1.0, 1.0, 1.0];
        let mbar = 28.96546f32 / kgmol;
        let mut wbeta = [0.0f32; NL + 1];
        let mut wgamma = [0.0f32; NL + 1];
        for k in 0..=NL {
            wbeta[k] = (NODES_TN[k + 4] - NODES_TN[k]) / 4.0;
            wgamma[k] = (NODES_TN[k + 5] - NODES_TN[k]) / 5.0;
        }
        Consts {
            deg2rad: PI / 180.0,
            doy2rad: 2.0 * PI / 365.0,
            lst2rad: PI / 12.0,
            tanh1: 1.0f32.tanh(),
            specmass: m.map(|x| x / kgmol),
            mbar,
            lnvmr: vmr.map(|x| x.ln()),
            g0divkb: G0 / KB * 1.0e3,
            mbarg0divkb: mbar * G0 / KB * 1.0e3,
            hgamma: 1.0 / 30.0,
            hoa: (KB * TOA) / ((16.0 / kgmol) * G0) * 1.0e-3,
            wbeta,
            wgamma,
            pi2_6: PI * PI / 6.0,
        }
    }
}

/// flang 執行期 DOT_PRODUCT（real(4) 以倍精度累加，最後捨入成單精度）
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let mut s = 0.0f64;
    for (x, y) in a.iter().zip(b) {
        s += *x as f64 * *y as f64;
    }
    s as f32
}

/// flang 執行期 MATMUL（向量 × 矩陣，單精度累加）：out(j) = Σ_i v(i)·m(i,j)
#[inline]
fn vecmat<const N: usize, const M: usize>(v: &[f32; N], m: &[[f32; M]; N]) -> [f32; M] {
    let mut out = [0.0f32; M];
    for i in 0..N {
        for j in 0..M {
            out[j] += v[i] * m[i][j];
        }
    }
    out
}

/// B-spline 值（msis_utils BSPLINE）：s[k-2][l+5] = S(l,k)，l = -5..0、k = 2..6；回傳最右非零 spline 索引 i
fn bspline(x: f32, nodes: &[f32], nd: usize, kmax: usize, eta: &[[f32; 5]; 31], s: &mut [[f32; 6]; 5]) -> i32 {
    *s = [[0.0; 6]; 5];
    let nd_i = nd as i32;
    if x >= nodes[nd] {
        return nd_i;
    }
    if x <= nodes[0] {
        return -1;
    }
    let (mut low, mut high) = (0usize, nd);
    let mut i = (low + high) / 2;
    while x < nodes[i] || x >= nodes[i + 1] {
        if x < nodes[i] {
            high = i;
        } else {
            low = i;
        }
        i = (low + high) / 2;
    }
    let ii = i as i32;
    let sl = |l: i32| (l + 5) as usize; // S 的 l 索引
    let wl = |l: i32| (l + 4) as usize; // w(-4:0) 的索引

    // 線性
    s[0][sl(0)] = (x - nodes[i]) * eta[i][0];
    if ii > 0 {
        s[0][sl(-1)] = 1.0 - s[0][sl(0)];
    }
    if ii >= nd_i - 1 {
        s[0][sl(0)] = 0.0;
    }
    // k = 3
    let mut w = [0.0f32; 5];
    w[wl(0)] = (x - nodes[i]) * eta[i][1];
    if ii != 0 {
        w[wl(-1)] = (x - nodes[i - 1]) * eta[i - 1][1];
    }
    if ii < nd_i - 2 {
        s[1][sl(0)] = w[wl(0)] * s[0][sl(0)];
    }
    if ii - 1 >= 0 && ii - 1 < nd_i - 2 {
        s[1][sl(-1)] = w[wl(-1)] * s[0][sl(-1)] + (1.0 - w[wl(0)]) * s[0][sl(0)];
    }
    if ii - 2 >= 0 {
        s[1][sl(-2)] = (1.0 - w[wl(-1)]) * s[0][sl(-1)];
    }
    // k = 4..kmax
    for k in 4..=kmax as i32 {
        let kc = (k - 2) as usize; // 本階在 s/eta 的欄
        let kp = kc - 1; // 前一階
        for l in (-(k - 2)..=0).rev() {
            let j = ii + l;
            if j < 0 {
                break;
            }
            w[wl(l)] = (x - nodes[j as usize]) * eta[j as usize][kc];
        }
        if ii < nd_i - (k - 1) {
            s[kc][sl(0)] = w[wl(0)] * s[kp][sl(0)];
        }
        for l in (-(k - 2)..=-1).rev() {
            if ii + l >= 0 && ii + l < nd_i - (k - 1) {
                s[kc][sl(l)] = w[wl(l)] * s[kp][sl(l)] + (1.0 - w[wl(l + 1)]) * s[kp][sl(l + 1)];
            }
        }
        if ii - (k - 1) >= 0 {
            s[kc][sl(-(k - 1))] = (1.0 - w[wl(-(k - 2))]) * s[kp][sl(-(k - 2))];
        }
    }
    ii
}

/// 雙對數函數（msis_utils DILOG，展開至三階）
fn dilog(x0: f32, c: &Consts) -> f32 {
    let mut x = x0;
    if x > 0.5 {
        let lnx = x.ln();
        x = 1.0 - x;
        let xx = x * x;
        let x4 = 4.0 * x;
        c.pi2_6
            - lnx * x.ln()
            - (4.0 * xx * (23.0 / 16.0 + x / 36.0 + xx / 576.0 + xx * x / 3600.0) + x4 + 3.0 * (1.0 - xx) * lnx)
                / (1.0 + x4 + xx)
    } else {
        let xx = x * x;
        let x4 = 4.0 * x;
        (4.0 * xx * (23.0 / 16.0 + x / 36.0 + xx / 576.0 + xx * x / 3600.0) + x4 + 3.0 * (1.0 - xx) * (1.0 - x).ln())
            / (1.0 + x4 + xx)
    }
}

/// 大地高度 → 重力位高度（msis_utils ALT2GPH，原碼即為倍精度）
fn alt2gph(lat: f64, alt: f64) -> f64 {
    const DEG2RAD: f64 = 0.017453292519943295;
    const A: f64 = 6378.1370 * 1e3;
    const FINV: f64 = 298.257223563;
    const W: f64 = 7292115e-11;
    const G0D: f64 = 9.80665;
    const X0SQ: f64 = 2e7 * 2e7;
    const HSQ: f64 = 1.2e7 * 1.2e7;
    // 原碼 `GM = 398600.4418 * 1d9`：398600.4418 為預設實數（單精度）字面值
    let gm: f64 = 398600.4418f32 as f64 * 1e9;
    let asq = A * A;
    let wsq = W * W;
    let f = 1.0 / FINV;
    let esq = 2.0 * f - f * f;
    let e = esq.sqrt();
    let elin = A * e;
    let elinsq = elin * elin;
    let epr = e / (1.0 - f);
    let q0 = ((1.0 + 3.0 / (epr * epr)) * epr.atan() - 3.0 / epr) / 2.0;
    let u0 = -gm * epr.atan() / elin - wsq * asq / 3.0;
    let gmdivelin = gm / elin;

    let altm = alt * 1000.0;
    let sinsqlat = (lat * DEG2RAD).sin().powi(2);
    let v = A / (1.0 - esq * sinsqlat).sqrt();
    let xsq = (v + altm).powi(2) * (1.0 - sinsqlat);
    let zsq = (v * (1.0 - esq) + altm).powi(2) * sinsqlat;
    let rsqminelinsq = xsq + zsq - elinsq;
    let usq = rsqminelinsq / 2.0 + (rsqminelinsq.powi(2) / 4.0 + elinsq * zsq).sqrt();
    let cossqdelta = zsq / usq;
    let epru = elin / usq.sqrt();
    let atanepru = epru.atan();
    let q = ((1.0 + 3.0 / (epru * epru)) * atanepru - 3.0 / epru) / 2.0;
    let mut u = -gmdivelin * atanepru - wsq * (asq * q * (cossqdelta - 1.0 / 3.0) / q0) / 2.0;
    let vc = if xsq <= X0SQ { (wsq / 2.0) * xsq } else { (wsq / 2.0) * (HSQ * ((xsq - X0SQ) / HSQ).tanh() + X0SQ) };
    u -= vc;
    (u - u0) / G0D / 1000.0
}

/// 溫度垂直剖面參數（msis_tfn tnparm）
#[derive(Default, Clone)]
struct Tpro {
    cf: [f32; NL + 1],
    tzeta_f: f32,
    tzeta_a: f32,
    dlntdz_a: f32,
    lndtot_f: f32,
    tex: f32,
    tgb0: f32,
    tb0: f32,
    sigma: f32,
    sigmasq: f32,
    b: f32,
    beta: [f32; NL + 1],
    gamma: [f32; NL + 1],
    cvs: f32,
    cvb: f32,
    cws: f32,
    cwb: f32,
    vzeta_f: f32,
    vzeta_a: f32,
    wzeta_a: f32,
    vzeta0: f32,
}

/// 物種密度垂直剖面參數（msis_dfn dnparm）
#[derive(Default, Clone)]
struct Dpro {
    ispec: usize,
    ln_phi_f: f32,
    lndref: f32,
    zeta_m: f32,
    hml: f32,
    hmu: f32,
    c: f32,
    zeta_c: f32,
    hc: f32,
    r: f32,
    zeta_r: f32,
    hr: f32,
    cf: [f32; NSPLO1 + 2],
    zref: f32,
    mi: [f32; 5],
    zeta_mi: [f32; 5],
    ami: [f32; 5],
    wmi: [f32; 5],
    xmi: [f32; 5],
    izref: f32,
    tref: f32,
    zmin: f32,
    zhyd: f32,
}

/// 已初始化的模式（msisinit：參數、開關與預先計算量）
pub struct Model {
    beta: Vec<f32>,
    swg: [bool; MAXNBF],
    smod: [bool; NL + 1],
    zsfx: [bool; MBF + 1],
    tsfx: [bool; MBF + 1],
    psfx: [bool; MBF + 1],
    masswgt: [f32; 10],
    eta_tn: [[f32; 5]; 31],
    eta_o1: [[f32; 5]; 31],
    eta_no: [[f32; 5]; 31],
    hrfact_o1_ref: f32,
    dhrfact_o1_ref: f32,
    hrfact_no_ref: f32,
    dhrfact_no_ref: f32,
    c: Consts,
}

/// 舊式 25 個開關 → 512 個基底函數開關（msis_init TSELEC）
fn tselec(sv: &[f32; 25]) -> [bool; MAXNBF] {
    let mut swg = [true; MAXNBF];
    let mut swleg = [0.0f32; 25];
    let mut swc = [0.0f32; 25];
    for i in 0..25 {
        swleg[i] = sv[i] % 2.0;
        swc[i] = if sv[i].abs() == 1.0 || sv[i].abs() == 2.0 { 1.0 } else { 0.0 };
    }
    let leg = |i: usize| swleg[i - 1];
    let cr = |i: usize| swc[i - 1];
    fn set(r: std::ops::RangeInclusive<usize>, v: bool, swg: &mut [bool; MAXNBF]) {
        for k in r {
            swg[k] = v;
        }
    }
    swg[0] = true;
    set(CSFX..=CSFX + NSFX - 1, leg(1) == 1.0, &mut swg);
    swg[310] = leg(1) == 1.0;
    set(1..=6, leg(2) == 1.0, &mut swg);
    set(304..=305, leg(2) == 1.0, &mut swg);
    set(311..=312, leg(2) == 1.0, &mut swg);
    set(313..=314, leg(2) == 1.0, &mut swg);
    for k in [7, 8, 11, 12, 15, 16, 19, 20] {
        swg[k] = leg(3) == 1.0;
    }
    set(306..=307, leg(3) == 1.0, &mut swg);
    for k in [21, 22, 25, 26, 29, 30, 33, 34] {
        swg[k] = leg(4) == 1.0;
    }
    set(308..=309, leg(4) == 1.0, &mut swg);
    for k in [9, 10, 13, 14, 17, 18] {
        swg[k] = leg(5) == 1.0;
    }
    for k in [23, 24, 27, 28, 31, 32] {
        swg[k] = leg(6) == 1.0;
    }
    set(35..=94, leg(7) == 1.0, &mut swg);
    set(300..=303, leg(7) == 1.0, &mut swg);
    set(95..=144, leg(8) == 1.0, &mut swg);
    set(145..=184, leg(14) == 1.0, &mut swg);
    swg[CMAG] = false;
    swg[CMAG + 1] = false;
    if leg(9) > 0.0 || leg(13) == 1.0 {
        swg[CMAG] = true;
        swg[CMAG + 1] = true;
    }
    if leg(9) < 0.0 {
        swg[CMAG] = false;
        swg[CMAG + 1] = true;
    }
    set(CMAG + 2..=CMAG + 12, leg(9) == 1.0, &mut swg);
    set(CMAG + 28..=CMAG + 40, leg(9) == -1.0, &mut swg);
    set(CSPW..=CSFX - 1, leg(11) == 1.0 && leg(10) == 1.0, &mut swg);
    set(CUT..=CUT + NUT - 1, leg(12) == 1.0 && leg(10) == 1.0, &mut swg);
    set(CMAG + 13..=CMAG + 25, leg(13) == 1.0 && leg(10) == 1.0, &mut swg);
    set(CMAG + 41..=CMAG + 53, leg(13) == 1.0 && leg(10) == 1.0, &mut swg);

    // 交叉項
    set(CSFXMOD..=CSFXMOD + NSFXMOD - 1, cr(1) == 1.0, &mut swg);
    if cr(1) == 0.0 {
        for r in [302..=303, 304..=305, 306..=307, 308..=309, 311..=314, 447..=447, 454..=454] {
            set(r, false, &mut swg);
        }
    }
    if cr(2) == 0.0 {
        for r in [9..=20, 23..=34, 35..=184, 185..=294, 392..=414, 420..=442, 449..=453] {
            set(r, false, &mut swg);
        }
    }
    if cr(3) == 0.0 {
        for r in [201..=204, 209..=212, 217..=220, 255..=258, 263..=266, 271..=274, 306..=307] {
            set(r, false, &mut swg);
        }
    }
    if cr(4) == 0.0 {
        for r in [225..=228, 233..=236, 241..=244, 275..=278, 283..=286, 291..=294, 308..=309] {
            set(r, false, &mut swg);
        }
    }
    if cr(5) == 0.0 {
        for r in [
            47..=50, 51..=54, 55..=58, 59..=62, 63..=66, 67..=70, 105..=108, 109..=112, 113..=116, 117..=120, 121..=124,
            153..=156, 157..=160, 161..=164, 165..=168, 197..=200, 205..=208, 213..=216, 259..=262, 267..=270, 394..=397,
            407..=410, 422..=425, 435..=438, 446..=446,
        ] {
            set(r, false, &mut swg);
        }
    }
    if cr(6) == 0.0 {
        for r in [221..=224, 229..=232, 237..=240, 279..=282, 287..=290] {
            set(r, false, &mut swg);
        }
    }
    if cr(7) == 0.0 {
        for r in [398..=401, 426..=429] {
            set(r, false, &mut swg);
        }
    }
    if cr(11) == 0.0 {
        for r in [402..=410, 430..=438, 452..=453] {
            set(r, false, &mut swg);
        }
    }
    if cr(12) == 0.0 {
        for r in [411..=414, 439..=440] {
            set(r, false, &mut swg);
        }
    }
    swg
}

impl Model {
    /// 以 pymsis 的 25 個 options 初始化（`create_options`；開關 9 = -1 為風暴模式）
    pub fn new(options: &[f32; 25]) -> Self {
        let c = Consts::new();
        assert_eq!(PARM_BYTES.len(), MAXNBF * NVERTPARM * 8, "msis21.parm 大小不符");
        let beta: Vec<f32> = PARM_BYTES
            .chunks_exact(8)
            .map(|b| f64::from_le_bytes(b.try_into().unwrap()) as f32)
            .collect();
        let mut smod = [false; NL + 1];
        for (ix, sm) in smod.iter_mut().enumerate() {
            let col = &beta[(COL_TN + ix) * MAXNBF..];
            *sm = col[CSFXMOD] != 0.0 || col[CSFXMOD + 1] != 0.0 || col[CSFXMOD + 2] != 0.0;
        }
        let mut zsfx = [false; MBF + 1];
        let mut tsfx = [false; MBF + 1];
        let mut psfx = [false; MBF + 1];
        for k in [9, 10, 13, 14, 17, 18] {
            zsfx[k] = true;
        }
        for t in tsfx.iter_mut().take(CSPW).skip(CTIDE) {
            *t = true;
        }
        for p in psfx.iter_mut().skip(CSPW).take(60) {
            *p = true;
        }
        let mut eta_tn = [[0.0f32; 5]; 31];
        let mut eta_o1 = [[0.0f32; 5]; 31];
        let mut eta_no = [[0.0f32; 5]; 31];
        for k in 2..=6 {
            for j in 0..=NL {
                eta_tn[j][k - 2] = 1.0 / (NODES_TN[j + k - 1] - NODES_TN[j]);
            }
        }
        for k in 2..=4 {
            for j in 0..=NDO1 - k + 1 {
                eta_o1[j][k - 2] = 1.0 / (NODES_O1[j + k - 1] - NODES_O1[j]);
            }
            for j in 0..=NDNO - k + 1 {
                eta_no[j][k - 2] = 1.0 / (NODES_NO[j + k - 1] - NODES_NO[j]);
            }
        }
        let zrefo1 = ZETAA;
        let zrefno = ZETAB;
        let g = ((zrefo1 - ZETAGAMMA) * c.hgamma).tanh();
        let hrfact_o1_ref = 0.5 * (1.0 + g);
        let dhrfact_o1_ref = (1.0 - (zrefo1 - ZETAGAMMA) * (1.0 - g) * c.hgamma) / hrfact_o1_ref;
        let g = ((zrefno - ZETAGAMMA) * c.hgamma).tanh();
        let hrfact_no_ref = 0.5 * (1.0 + g);
        let dhrfact_no_ref = (1.0 - (zrefno - ZETAGAMMA) * (1.0 - g) * c.hgamma) / hrfact_no_ref;
        // 質量密度權重：全部物種計入（N2..異常氧），NO 不計
        let mut masswgt = [0.0f32; 10];
        for i in 1..9 {
            masswgt[i] = 1.0 * c.specmass[i];
        }
        Model {
            beta,
            swg: tselec(options),
            smod,
            zsfx,
            tsfx,
            psfx,
            masswgt,
            eta_tn,
            eta_o1,
            eta_no,
            hrfact_o1_ref,
            dhrfact_o1_ref,
            hrfact_no_ref,
            dhrfact_no_ref,
            c,
        }
    }

    /// 參數子集 `base` 的第 iz 個垂直參數（512 個基底函數係數）
    #[inline]
    fn col(&self, base: usize, iz: usize) -> &[f32] {
        let o = (base + iz) * MAXNBF;
        &self.beta[o..o + MAXNBF]
    }

    /// 線性項 Σ beta(0:mbf)·gf(0:mbf)
    #[inline]
    fn lin(&self, base: usize, iz: usize, gf: &[f32; MAXNBF]) -> f32 {
        dot(&self.col(base, iz)[..=MBF], &gf[..=MBF])
    }

    /// 地磁項（msis_gfn GEOMAG），p0 為該垂直參數的完整 512 係數欄
    fn geomag_col(&self, base: usize, iz: usize, gf: &[f32; MAXNBF]) -> f32 {
        let col = self.col(base, iz);
        self.geomag(&col[CMAG..CMAG + NMAG], &gf[CMAG..CMAG + 13], &gf[CMAG + 13..CMAG + 27])
    }

    fn utdep_col(&self, base: usize, iz: usize, gf: &[f32; MAXNBF]) -> f32 {
        let col = self.col(base, iz);
        self.utdep(&col[CUT..CUT + NUT], &gf[CUT..CUT + 9])
    }

    /// 基底函數（msis_gfn GLOBE）
    #[allow(clippy::too_many_arguments)]
    fn globe(&self, doy: f32, utsec: f32, lat: f32, lon: f32, sfluxavg: f32, sflux: f32, ap: &[f32; 7]) -> [f32; MAXNBF] {
        let c = &self.c;
        let mut plg = [[0.0f32; 7]; 7]; // plg[n][m]
        let clat = (lat * c.deg2rad).sin();
        let slat = (lat * c.deg2rad).cos();
        let clat2 = clat * clat;
        let clat4 = clat2 * clat2;
        let slat2 = slat * slat;
        plg[0][0] = 1.0;
        plg[1][0] = clat;
        plg[2][0] = 0.5 * (3.0 * clat2 - 1.0);
        plg[3][0] = 0.5 * (5.0 * clat * clat2 - 3.0 * clat);
        plg[4][0] = (35.0 * clat4 - 30.0 * clat2 + 3.0) / 8.0;
        plg[5][0] = (63.0 * clat2 * clat2 * clat - 70.0 * clat2 * clat + 15.0 * clat) / 8.0;
        plg[6][0] = (11.0 * clat * plg[5][0] - 5.0 * plg[4][0]) / 6.0;
        plg[1][1] = slat;
        plg[2][1] = 3.0 * clat * slat;
        plg[3][1] = 1.5 * (5.0 * clat2 - 1.0) * slat;
        plg[4][1] = 2.5 * (7.0 * clat2 * clat - 3.0 * clat) * slat;
        plg[5][1] = 1.875 * (21.0 * clat4 - 14.0 * clat2 + 1.0) * slat;
        plg[6][1] = (11.0 * clat * plg[5][1] - 6.0 * plg[4][1]) / 5.0;
        plg[2][2] = 3.0 * slat2;
        plg[3][2] = 15.0 * slat2 * clat;
        plg[4][2] = 7.5 * (7.0 * clat2 - 1.0) * slat2;
        plg[5][2] = 3.0 * clat * plg[4][2] - 2.0 * plg[3][2];
        plg[6][2] = (11.0 * clat * plg[5][2] - 7.0 * plg[4][2]) / 4.0;
        plg[3][3] = 15.0 * slat2 * slat;
        plg[4][3] = 105.0 * slat2 * slat * clat;
        plg[5][3] = (9.0 * clat * plg[4][3] - 7.0 * plg[3][3]) / 2.0;
        plg[6][3] = (11.0 * clat * plg[5][3] - 8.0 * plg[4][3]) / 3.0;

        let cdoy = [(c.doy2rad * doy).cos(), (c.doy2rad * doy * 2.0).cos()];
        let sdoy = [(c.doy2rad * doy).sin(), (c.doy2rad * doy * 2.0).sin()];
        let lst = (utsec / 3600.0 + lon / 15.0 + 24.0) % 24.0;
        let clst = [(c.lst2rad * lst).cos(), (c.lst2rad * lst * 2.0).cos(), (c.lst2rad * lst * 3.0).cos()];
        let slst = [(c.lst2rad * lst).sin(), (c.lst2rad * lst * 2.0).sin(), (c.lst2rad * lst * 3.0).sin()];
        let clon = [(c.deg2rad * lon).cos(), (c.deg2rad * lon * 2.0).cos()];
        let slon = [(c.deg2rad * lon).sin(), (c.deg2rad * lon * 2.0).sin()];

        let mut bf = [0.0f32; MAXNBF];
        let mut k = 0usize;
        // 與時間無關（純緯度）
        for row in plg.iter() {
            bf[k] = row[0];
            k += 1;
        }
        // 年內變化（年、半年）
        for s in 0..2 {
            for row in plg.iter() {
                let pl = row[0];
                bf[k] = pl * cdoy[s];
                bf[k + 1] = pl * sdoy[s];
                k += 2;
            }
        }
        // 遷移潮汐（地方時）
        debug_assert_eq!(k, CTIDE);
        for l in 1..=3 {
            let (coslst, sinlst) = (clst[l - 1], slst[l - 1]);
            for row in plg.iter().skip(l) {
                let pl = row[l];
                bf[k] = pl * coslst;
                bf[k + 1] = pl * sinlst;
                k += 2;
            }
            for s in 0..2 {
                let (cosdoy, sindoy) = (cdoy[s], sdoy[s]);
                for row in plg.iter().skip(l) {
                    let pl = row[l];
                    bf[k] = pl * coslst * cosdoy;
                    bf[k + 1] = pl * sinlst * cosdoy;
                    bf[k + 2] = pl * coslst * sindoy;
                    bf[k + 3] = pl * sinlst * sindoy;
                    k += 4;
                }
            }
        }
        // 駐波（經度）
        debug_assert_eq!(k, CSPW);
        for m in 1..=2 {
            let (coslon, sinlon) = (clon[m - 1], slon[m - 1]);
            for row in plg.iter().skip(m) {
                let pl = row[m];
                bf[k] = pl * coslon;
                bf[k + 1] = pl * sinlon;
                k += 2;
            }
            for s in 0..2 {
                let (cosdoy, sindoy) = (cdoy[s], sdoy[s]);
                for row in plg.iter().skip(m) {
                    let pl = row[m];
                    bf[k] = pl * coslon * cosdoy;
                    bf[k + 1] = pl * sinlon * cosdoy;
                    bf[k + 2] = pl * coslon * sindoy;
                    bf[k + 3] = pl * sinlon * sindoy;
                    k += 4;
                }
            }
        }
        // 線性太陽通量項
        debug_assert_eq!(k, CSFX);
        let sfluxavgref = 150.0f32;
        let cutoff = 150.0f32;
        let dfa = sfluxavg - sfluxavgref;
        let df = sflux - sfluxavg;
        bf[k] = dfa;
        bf[k + 1] = dfa * dfa;
        bf[k + 2] = df;
        bf[k + 3] = df * df;
        bf[k + 4] = df * dfa;
        k += NSFX;
        // 其他線性項
        debug_assert_eq!(k, CEXTRA);
        let sza = self.solzen(doy, lst, lat);
        bf[k] = -0.5 * ((sza - 98.0) / 6.0).tanh();
        bf[k + 1] = -0.5 * ((sza - 101.5) / 20.0).tanh();
        bf[k + 2] = dfa * bf[k];
        bf[k + 3] = dfa * bf[k + 1];
        bf[k + 4] = dfa * plg[2][0];
        bf[k + 5] = dfa * plg[4][0];
        bf[k + 6] = dfa * plg[0][0] * cdoy[0];
        bf[k + 7] = dfa * plg[0][0] * sdoy[0];
        bf[k + 8] = dfa * plg[0][0] * cdoy[1];
        bf[k + 9] = dfa * plg[0][0] * sdoy[1];
        bf[k + 10] = if sfluxavg <= cutoff { dfa * dfa } else { (cutoff - sfluxavgref) * (2.0 * dfa - (cutoff - sfluxavgref)) };
        bf[k + 11] = bf[k + 10] * plg[2][0];
        bf[k + 12] = bf[k + 10] * plg[4][0];
        bf[k + 13] = df * plg[2][0];
        bf[k + 14] = df * plg[4][0];

        // 非線性項：太陽通量調變
        let k = CSFXMOD;
        bf[k] = dfa;
        bf[k + 1] = dfa * dfa;
        bf[k + 2] = df;
        bf[k + 3] = df * df;
        bf[k + 4] = df * dfa;
        // 舊式地磁項所需量
        let k = CMAG;
        for i in 0..7 {
            bf[k + i] = ap[i] - 4.0;
        }
        bf[k + 8] = c.doy2rad * doy;
        bf[k + 9] = c.lst2rad * lst;
        bf[k + 10] = c.deg2rad * lon;
        bf[k + 11] = c.lst2rad * utsec / 3600.0;
        bf[k + 12] = lat.abs();
        let mut k = k + 13;
        for m in 0..2 {
            for row in plg.iter() {
                bf[k] = row[m];
                k += 1;
            }
        }
        // 舊式世界時項所需量
        let k = CUT;
        bf[k] = c.lst2rad * utsec / 3600.0;
        bf[k + 1] = c.doy2rad * doy;
        bf[k + 2] = dfa;
        bf[k + 3] = c.deg2rad * lon;
        bf[k + 4] = plg[1][0];
        bf[k + 5] = plg[3][0];
        bf[k + 6] = plg[5][0];
        bf[k + 7] = plg[3][2];
        bf[k + 8] = plg[5][2];

        // 套用開關（只作用於線性項）
        for (b, on) in bf.iter_mut().zip(self.swg.iter()).take(MBF + 1) {
            if !on {
                *b = 0.0;
            }
        }
        bf
    }

    /// 太陽天頂角（msis_gfn SOLZEN，改寫自 IRI）
    fn solzen(&self, ddd: f32, lst: f32, lat: f32) -> f32 {
        let c = &self.c;
        let humr = PI / 12.0;
        let p: [f32; 5] = [0.017203534, 0.034407068, 0.051610602, 0.068814136, 0.103221204];
        let teqnx = ddd + 0.9369;
        let mut dec = 23.256 * (p[0] * (teqnx - 82.242)).sin() + 0.381 * (p[1] * (teqnx - 44.855)).sin()
            + 0.167 * (p[2] * (teqnx - 23.355)).sin()
            - 0.013 * (p[3] * (teqnx + 11.97)).sin()
            + 0.011 * (p[4] * (teqnx - 10.410)).sin()
            + 0.339137;
        dec *= c.deg2rad;
        let tf = teqnx - 0.5;
        let teqt = -7.38 * (p[0] * (tf - 4.0)).sin() - 9.87 * (p[1] * (tf + 9.0)).sin() + 0.27 * (p[2] * (tf - 53.0)).sin()
            - 0.2 * (p[3] * (tf - 17.0)).cos();
        let phi = humr * (lst - 12.0) + teqt * c.deg2rad / 4.0;
        let rlat = lat * c.deg2rad;
        let mut cosx = rlat.sin() * dec.sin() + rlat.cos() * dec.cos() * phi.cos();
        if cosx.abs() > 1.0 {
            cosx = 1.0f32.copysign(cosx);
        }
        cosx.acos() / c.deg2rad
    }

    /// 舊式太陽通量非線性調變（msis_gfn SFLUXMOD）
    fn sfluxmod(&self, base: usize, iz: usize, gf: &[f32; MAXNBF], dffact: f32) -> f32 {
        let b = self.col(base, iz);
        let f1 = if self.swg[CSFXMOD] {
            b[CSFXMOD] * gf[CSFXMOD] + (b[CSFX + 2] * gf[CSFXMOD + 2] + b[CSFX + 3] * gf[CSFXMOD + 3]) * dffact
        } else {
            0.0
        };
        let f2 = if self.swg[CSFXMOD + 1] {
            b[CSFXMOD + 1] * gf[CSFXMOD] + (b[CSFX + 2] * gf[CSFXMOD + 2] + b[CSFX + 3] * gf[CSFXMOD + 3]) * dffact
        } else {
            0.0
        };
        let f3 = if self.swg[CSFXMOD + 2] { b[CSFXMOD + 2] * gf[CSFXMOD] } else { 0.0 };
        let mut sum = 0.0f32;
        for j in 0..=MBF {
            if self.zsfx[j] {
                sum += b[j] * gf[j] * f1;
            } else if self.tsfx[j] {
                sum += b[j] * gf[j] * f2;
            } else if self.psfx[j] {
                sum += b[j] * gf[j] * f3;
            }
        }
        sum
    }

    /// 舊式地磁非線性項（msis_gfn GEOMAG）：日均 Ap 模式或 3 小時 ap 歷史（風暴）模式
    fn geomag(&self, p0: &[f32], bf: &[f32], plgv: &[f32]) -> f32 {
        let sw = &self.swg[CMAG..CMAG + NMAG];
        if !(sw[0] || sw[1]) {
            return 0.0;
        }
        let plg = |n: usize, m: usize| plgv[n + 7 * m];
        let mut p = [0.0f32; NMAG];
        p.copy_from_slice(p0);
        let g0fn = |a: f32, k00r: f32, k00s: f32| a + (k00r - 1.0) * (a + ((-a * k00s).exp() - 1.0) / k00s);
        if sw[0] == sw[1] {
            // 日均 Ap 模式
            if p[1] == 0.0 {
                return 0.0;
            }
            for i in 2..=25 {
                if !sw[i] {
                    p[i] = 0.0;
                }
            }
            p[8] = p0[8];
            let dela = g0fn(bf[0], p[0], p[1]);
            (p[2] * plg(0, 0) + p[3] * plg(2, 0) + p[4] * plg(4, 0)
                + (p[5] * plg(1, 0) + p[6] * plg(3, 0) + p[7] * plg(5, 0)) * (bf[8] - p[8]).cos()
                + (p[9] * plg(1, 1) + p[10] * plg(3, 1) + p[11] * plg(5, 1)) * (bf[9] - p[12]).cos()
                + (1.0 + p[13] * plg(1, 0)) * (p[14] * plg(2, 1) + p[15] * plg(4, 1) + p[16] * plg(6, 1)) * (bf[10] - p[17]).cos()
                + (p[18] * plg(1, 1) + p[19] * plg(3, 1) + p[20] * plg(5, 1)) * (bf[10] - p[21]).cos() * (bf[8] - p[8]).cos()
                + (p[22] * plg(1, 0) + p[23] * plg(3, 0) + p[24] * plg(5, 0)) * (bf[11] - p[25]).cos())
                * dela
        } else {
            // 3 小時 ap 歷史模式
            if p[28] == 0.0 {
                return 0.0;
            }
            for i in 30..NMAG {
                if !sw[i] {
                    p[i] = 0.0;
                }
            }
            p[36] = p0[36];
            let gbeta = p[28] / (1.0 + p[29] * (45.0 - bf[12]));
            let ex = (-10800.0 * gbeta).exp();
            let sumex = 1.0 + (1.0 - ex.powf(19.0)) * ex.powf(0.5) / (1.0 - ex);
            let mut g = [0.0f32; 7];
            for i in 1..=6 {
                g[i] = g0fn(bf[i], p[26], p[27]);
            }
            let dela = (g[1]
                + (g[2] * ex + g[3] * ex * ex + g[4] * ex.powf(3.0)
                    + (g[5] * ex.powf(4.0) + g[6] * ex.powf(12.0)) * (1.0 - ex.powf(8.0)) / (1.0 - ex)))
                / sumex;
            (p[30] * plg(0, 0) + p[31] * plg(2, 0) + p[32] * plg(4, 0)
                + (p[33] * plg(1, 0) + p[34] * plg(3, 0) + p[35] * plg(5, 0)) * (bf[8] - p[36]).cos()
                + (p[37] * plg(1, 1) + p[38] * plg(3, 1) + p[39] * plg(5, 1)) * (bf[9] - p[40]).cos()
                + (1.0 + p[41] * plg(1, 0)) * (p[42] * plg(2, 1) + p[43] * plg(4, 1) + p[44] * plg(6, 1)) * (bf[10] - p[45]).cos()
                + (p[46] * plg(1, 1) + p[47] * plg(3, 1) + p[48] * plg(5, 1)) * (bf[10] - p[49]).cos() * (bf[8] - p[36]).cos()
                + (p[50] * plg(1, 0) + p[51] * plg(3, 0) + p[52] * plg(5, 0)) * (bf[11] - p[53]).cos())
                * dela
        }
    }

    /// 舊式世界時非線性項（msis_gfn UTDEP）
    fn utdep(&self, p0: &[f32], bf: &[f32]) -> f32 {
        let sw = &self.swg[CUT..CUT + NUT];
        let mut p = [0.0f32; NUT];
        p.copy_from_slice(p0);
        for i in 3..NUT {
            if !sw[i] {
                p[i] = 0.0;
            }
        }
        (bf[0] - p[0]).cos()
            * (1.0 + p[3] * bf[4] * (bf[1] - p[1]).cos())
            * (1.0 + p[4] * bf[2])
            * (1.0 + p[5] * bf[4])
            * (p[6] * bf[4] + p[7] * bf[5] + p[8] * bf[6])
            + (bf[0] - p[2] + 2.0 * bf[3]).cos() * (p[9] * bf[7] + p[10] * bf[8]) * (1.0 + p[11] * bf[2])
    }

    /// 溫度剖面參數（msis_tfn TFNPARM）
    fn tfnparm(&self, gf: &[f32; MAXNBF]) -> Tpro {
        let c = &self.c;
        let tn = |iz: usize| self.col(COL_TN, iz);
        let mut t = Tpro::default();
        for ix in 0..ITB0 {
            t.cf[ix] = self.lin(COL_TN, ix, gf);
        }
        for ix in 0..ITB0 {
            if self.smod[ix] {
                t.cf[ix] += self.sfluxmod(COL_TN, ix, gf, 1.0 / tn(ix)[0]);
            }
        }
        // 外氣層溫度
        t.tex = self.lin(COL_TN, ITEX, gf);
        t.tex += self.sfluxmod(COL_TN, ITEX, gf, 1.0 / tn(ITEX)[0]);
        t.tex += self.geomag_col(COL_TN, ITEX, gf);
        t.tex += self.utdep_col(COL_TN, ITEX, gf);
        // zetaB（122.5 km）溫度梯度
        t.tgb0 = self.lin(COL_TN, ITGB0, gf);
        if self.smod[ITGB0] {
            t.tgb0 += self.sfluxmod(COL_TN, ITGB0, gf, 1.0 / tn(ITGB0)[0]);
        }
        t.tgb0 += self.geomag_col(COL_TN, ITGB0, gf);
        // zetaB 溫度
        t.tb0 = self.lin(COL_TN, ITB0, gf);
        if self.smod[ITB0] {
            t.tb0 += self.sfluxmod(COL_TN, ITB0, gf, 1.0 / tn(ITB0)[0]);
        }
        t.tb0 += self.geomag_col(COL_TN, ITB0, gf);
        // 形狀因子
        t.sigma = t.tgb0 / (t.tex - t.tb0);
        // 最上三個 spline 係數以 C2 連續約束
        let b1 = 1.0 / t.tb0;
        let b2 = -t.tgb0 / (t.tb0 * t.tb0);
        let b3 = -b2 * (t.sigma + 2.0 * t.tgb0 / t.tb0);
        let top = vecmat(&[b1, b2, b3], &C2TN);
        t.cf[ITB0..=ITEX].copy_from_slice(&top);
        // zetaF（70 km）參考溫度
        t.tzeta_f = 1.0 / dot(&t.cf[IZFX..IZFX + 3], &S4ZETAF);
        // zetaA（85 km）參考溫度與梯度
        t.tzeta_a = 1.0 / dot(&t.cf[IZAX..IZAX + 3], &S4ZETAA);
        t.dlntdz_a = -dot(&t.cf[IZAX..IZAX + 3], &WGHTAXDZ) * t.tzeta_a;
        // 1/T 一次、二次積分的 spline 係數
        t.beta[0] = t.cf[0] * c.wbeta[0];
        for ix in 1..=NL {
            t.beta[ix] = t.beta[ix - 1] + t.cf[ix] * c.wbeta[ix];
        }
        t.gamma[0] = t.beta[0] * c.wgamma[0];
        for ix in 1..=NL {
            t.gamma[ix] = t.gamma[ix - 1] + t.beta[ix] * c.wgamma[ix];
        }
        // 積分項與常數
        t.b = 1.0 - t.tb0 / t.tex;
        t.sigmasq = t.sigma * t.sigma;
        t.cvs = -dot(&t.beta[ITB0 - 1..=ITB0 + 2], &S5ZETAB);
        t.cws = -dot(&t.gamma[ITB0 - 2..=ITB0 + 2], &S6ZETAB);
        t.cvb = -(1.0 - t.b).ln() / (t.sigma * t.tex);
        t.cwb = -dilog(t.b, c) / (t.sigmasq * t.tex);
        t.vzeta_f = dot(&t.beta[IZFX - 1..=IZFX + 2], &S5ZETAF) + t.cvs;
        t.vzeta_a = dot(&t.beta[IZAX - 1..=IZAX + 2], &S5ZETAA) + t.cvs;
        t.wzeta_a = dot(&t.gamma[IZAX - 2..=IZAX + 2], &S6ZETAA) + t.cvs * (ZETAA - ZETAB) + t.cws;
        t.vzeta0 = dot(&t.beta[0..=2], &S5ZETA0) + t.cvs;
        // zetaF 總數密度
        t.lndtot_f = LNP0 - c.mbarg0divkb * (t.vzeta_f - t.vzeta0) - (KB * t.tzeta_f).ln();
        t
    }

    /// 物種密度剖面參數（msis_dfn DFNPARM）
    fn dfnparm(&self, ispec: usize, gf: &[f32; MAXNBF], tp: &Tpro) -> Dpro {
        let c = &self.c;
        let mut d = Dpro { ispec, ..Default::default() };
        let b0 = |base: usize, iz: usize| self.col(base, iz)[0];
        match ispec {
            2 => {
                d.ln_phi_f = c.lnvmr[1];
                d.lndref = tp.lndtot_f + d.ln_phi_f;
                d.zref = ZETAF;
                d.zmin = -1.0;
                d.zhyd = ZETAF;
                d.zeta_m = self.lin(COL_N2, 1, gf);
                d.hml = b0(COL_N2, 2);
                d.hmu = b0(COL_N2, 3);
                d.r = 0.0; // N2Rflag = false（pymsis 預設）
                d.zeta_r = b0(COL_N2, 8);
                d.hr = b0(COL_N2, 9);
            }
            3 => {
                d.ln_phi_f = c.lnvmr[2];
                d.lndref = tp.lndtot_f + d.ln_phi_f;
                d.zref = ZETAF;
                d.zmin = -1.0;
                d.zhyd = ZETAF;
                d.zeta_m = b0(COL_O2, 1);
                d.hml = b0(COL_O2, 2);
                d.hmu = b0(COL_O2, 3);
                d.r = self.lin(COL_O2, 7, gf);
                d.r += self.geomag_col(COL_O2, 7, gf);
                d.zeta_r = b0(COL_O2, 8);
                d.hr = b0(COL_O2, 9);
            }
            4 => {
                d.ln_phi_f = 0.0;
                d.lndref = self.lin(COL_O1, 0, gf);
                d.zref = ZETAA;
                d.zmin = NODES_O1[3];
                d.zhyd = ZETAA;
                d.zeta_m = b0(COL_O1, 1);
                d.hml = b0(COL_O1, 2);
                d.hmu = b0(COL_O1, 3);
                d.c = self.lin(COL_O1, 4, gf);
                d.zeta_c = b0(COL_O1, 5);
                d.hc = b0(COL_O1, 6);
                d.r = self.lin(COL_O1, 7, gf);
                d.r += self.sfluxmod(COL_O1, 7, gf, 0.0);
                d.r += self.geomag_col(COL_O1, 7, gf);
                d.r += self.utdep_col(COL_O1, 7, gf);
                d.zeta_r = b0(COL_O1, 8);
                d.hr = b0(COL_O1, 9);
                for izf in 0..NSPLO1 {
                    d.cf[izf] = self.lin(COL_O1, izf + 10, gf);
                }
            }
            5 => {
                d.ln_phi_f = c.lnvmr[4];
                d.lndref = tp.lndtot_f + d.ln_phi_f;
                d.zref = ZETAF;
                d.zmin = -1.0;
                d.zhyd = ZETAF;
                d.zeta_m = b0(COL_HE, 1);
                d.hml = b0(COL_HE, 2);
                d.hmu = b0(COL_HE, 3);
                d.r = self.lin(COL_HE, 7, gf);
                d.r += self.sfluxmod(COL_HE, 7, gf, 1.0);
                d.r += self.geomag_col(COL_HE, 7, gf);
                d.r += self.utdep_col(COL_HE, 7, gf);
                d.zeta_r = b0(COL_HE, 8);
                d.hr = b0(COL_HE, 9);
            }
            6 => {
                d.ln_phi_f = 0.0;
                d.lndref = self.lin(COL_H1, 0, gf);
                d.zref = ZETAA;
                d.zmin = 75.0;
                d.zhyd = ZETAF;
                d.zeta_m = b0(COL_H1, 1);
                d.hml = b0(COL_H1, 2);
                d.hmu = b0(COL_H1, 3);
                d.c = self.lin(COL_H1, 4, gf);
                d.zeta_c = self.lin(COL_H1, 5, gf);
                d.hc = b0(COL_H1, 6);
                d.r = self.lin(COL_H1, 7, gf);
                d.r += self.sfluxmod(COL_H1, 7, gf, 0.0);
                d.r += self.geomag_col(COL_H1, 7, gf);
                d.r += self.utdep_col(COL_H1, 7, gf);
                d.zeta_r = b0(COL_H1, 8);
                d.hr = b0(COL_H1, 9);
            }
            7 => {
                d.ln_phi_f = c.lnvmr[6];
                d.lndref = tp.lndtot_f + d.ln_phi_f;
                d.zref = ZETAF;
                d.zmin = -1.0;
                d.zhyd = ZETAF;
                d.zeta_m = b0(COL_AR, 1);
                d.hml = b0(COL_AR, 2);
                d.hmu = b0(COL_AR, 3);
                d.r = self.lin(COL_AR, 7, gf);
                d.r += self.geomag_col(COL_AR, 7, gf);
                d.r += self.utdep_col(COL_AR, 7, gf);
                d.zeta_r = b0(COL_AR, 8);
                d.hr = b0(COL_AR, 9);
            }
            8 => {
                d.ln_phi_f = 0.0;
                d.lndref = self.lin(COL_N1, 0, gf);
                d.lndref += self.sfluxmod(COL_N1, 0, gf, 0.0);
                d.lndref += self.geomag_col(COL_N1, 0, gf);
                d.lndref += self.utdep_col(COL_N1, 0, gf);
                d.zref = ZETAB;
                d.zmin = 90.0;
                d.zhyd = ZETAF;
                d.zeta_m = b0(COL_N1, 1);
                d.hml = b0(COL_N1, 2);
                d.hmu = b0(COL_N1, 3);
                d.c = b0(COL_N1, 4);
                d.zeta_c = b0(COL_N1, 5);
                d.hc = b0(COL_N1, 6);
                d.r = self.lin(COL_N1, 7, gf);
                d.zeta_r = b0(COL_N1, 8);
                d.hr = b0(COL_N1, 9);
            }
            9 => {
                // 異常氧（沿用 NRLMSISE-00 剖面），不需其他參數
                d.lndref = self.lin(COL_OA, 0, gf);
                d.lndref += self.geomag_col(COL_OA, 0, gf);
                d.zref = ZETAB;
                d.zmin = 120.0;
                d.zhyd = 0.0;
                d.c = b0(COL_OA, 4);
                d.zeta_c = b0(COL_OA, 5);
                d.hc = b0(COL_OA, 6);
                return d;
            }
            10 => {
                if b0(COL_NO, 0) == 0.0 {
                    d.lndref = 0.0;
                    return d;
                }
                d.ln_phi_f = 0.0;
                d.lndref = self.lin(COL_NO, 0, gf);
                d.lndref += self.geomag_col(COL_NO, 0, gf);
                d.zref = ZETAB;
                d.zmin = 72.5;
                d.zhyd = ZETAB;
                d.zeta_m = self.lin(COL_NO, 1, gf);
                d.hml = self.lin(COL_NO, 2, gf);
                d.hmu = self.lin(COL_NO, 3, gf);
                d.c = self.lin(COL_NO, 4, gf);
                d.c += self.geomag_col(COL_NO, 4, gf);
                d.zeta_c = self.lin(COL_NO, 5, gf);
                d.hc = self.lin(COL_NO, 6, gf);
                d.r = self.lin(COL_NO, 7, gf);
                d.zeta_r = self.lin(COL_NO, 8, gf);
                d.hr = self.lin(COL_NO, 9, gf);
                for izf in 0..NSPLNO {
                    d.cf[izf] = self.lin(COL_NO, izf + 10, gf);
                    d.cf[izf] += self.geomag_col(COL_NO, izf + 10, gf);
                }
            }
            _ => unreachable!("MSIS 2.1 物種索引 {ispec} 不存在"),
        }

        // 分段有效質量剖面與積分項
        d.zeta_mi[0] = d.zeta_m - 2.0 * d.hml;
        d.zeta_mi[1] = d.zeta_m - d.hml;
        d.zeta_mi[2] = d.zeta_m;
        d.zeta_mi[3] = d.zeta_m + d.hmu;
        d.zeta_mi[4] = d.zeta_m + 2.0 * d.hmu;
        d.mi[0] = c.mbar;
        d.mi[4] = c.specmass[ispec - 1];
        d.mi[2] = (d.mi[0] + d.mi[4]) / 2.0;
        let delm = c.tanh1 * (d.mi[4] - d.mi[0]) / 2.0;
        d.mi[1] = d.mi[2] - delm;
        d.mi[3] = d.mi[2] + delm;
        for i in 0..4 {
            d.ami[i] = (d.mi[i + 1] - d.mi[i]) / (d.zeta_mi[i + 1] - d.zeta_mi[i]);
        }
        let mut si = [[0.0f32; 6]; 5];
        for i in 0..5 {
            let delz = d.zeta_mi[i] - ZETAB;
            if d.zeta_mi[i] < ZETAB {
                let iz = bspline(d.zeta_mi[i], &NODES_TN, ND + 2, 6, &self.eta_tn, &mut si);
                d.wmi[i] = spline_dot(&tp.gamma, iz, &si[4], 5) + tp.cvs * delz + tp.cws;
            } else {
                d.wmi[i] = (0.5 * delz * delz + dilog(tp.b * (-tp.sigma * delz).exp(), c) / tp.sigmasq) / tp.tex
                    + tp.cvb * delz
                    + tp.cwb;
            }
        }
        d.xmi[0] = -d.ami[0] * d.wmi[0];
        for i in 1..4 {
            d.xmi[i] = d.xmi[i - 1] - d.wmi[i] * (d.ami[i] - d.ami[i - 1]);
        }
        d.xmi[4] = d.xmi[3] + d.wmi[4] * d.ami[3];

        // 參考高度的靜力積分與溫度
        let mzref;
        if d.zref == ZETAF {
            mzref = c.mbar;
            d.tref = tp.tzeta_f;
            d.izref = c.mbar * tp.vzeta_f;
        } else if d.zref == ZETAB {
            mzref = pwmp(d.zref, &d.zeta_mi, &d.mi, &d.ami);
            d.tref = tp.tb0;
            d.izref = 0.0;
            if ZETAB > d.zeta_mi[0] && ZETAB < d.zeta_mi[4] {
                let i = seg_index(ZETAB, &d.zeta_mi);
                d.izref -= d.xmi[i];
            } else {
                d.izref -= d.xmi[4];
            }
        } else {
            // zref == zetaA
            mzref = pwmp(d.zref, &d.zeta_mi, &d.mi, &d.ami);
            d.tref = tp.tzeta_a;
            d.izref = mzref * tp.vzeta_a;
            if ZETAA > d.zeta_mi[0] && ZETAA < d.zeta_mi[4] {
                let i = seg_index(ZETAA, &d.zeta_mi);
                d.izref -= d.ami[i] * tp.wzeta_a + d.xmi[i];
            } else {
                d.izref -= d.xmi[4];
            }
        }

        // O（85 km）與 NO（122.5 km）的 C1 連續約束
        if ispec == 4 || ispec == 10 {
            let (hrref, dhrref, adj, mat, tgrad_t, dlnt) = if ispec == 4 {
                (self.hrfact_o1_ref, self.dhrfact_o1_ref, C1O1ADJ, C1O1, tp.tzeta_a, tp.dlntdz_a)
            } else {
                (self.hrfact_no_ref, self.dhrfact_no_ref, C1NOADJ, C1NO, tp.tb0, tp.tgb0 / tp.tb0)
            };
            let cterm = d.c * (-(d.zref - d.zeta_c) / d.hc).exp();
            let rterm0 = ((d.zref - d.zeta_r) / (hrref * d.hr)).tanh();
            let rterm = d.r * (1.0 + rterm0);
            let bc1 = d.lndref - cterm + rterm - d.cf[7] * adj[0];
            let bc2 = -mzref * c.g0divkb / tgrad_t - dlnt + cterm / d.hc + rterm * (1.0 - rterm0) / d.hr * dhrref
                - d.cf[7] * adj[1];
            let v = vecmat(&[bc1, bc2], &mat);
            d.cf[8] = v[0];
            d.cf[9] = v[1];
        }
        d
    }

    /// 單一物種在重力位高度 z 的數密度（msis_dfn DFNX）
    #[allow(clippy::too_many_arguments)]
    fn dfnx(&self, z: f32, tnz: f32, lndtotz: f32, vz: f32, wz: f32, hrfact: f32, d: &Dpro) -> f32 {
        let c = &self.c;
        if z < d.zmin {
            return DMISSING;
        }
        if d.ispec == 9 {
            let v = d.lndref - (z - d.zref) / c.hoa - d.c * (-(z - d.zeta_c) / d.hc).exp();
            return v.exp();
        }
        if d.ispec == 10 && d.lndref == 0.0 {
            return DMISSING;
        }
        let ccor = match d.ispec {
            2 | 3 | 5 | 7 => d.r * (1.0 + ((z - d.zeta_r) / (hrfact * d.hr)).tanh()),
            _ => -d.c * (-(z - d.zeta_c) / d.hc).exp() + d.r * (1.0 + ((z - d.zeta_r) / (hrfact * d.hr)).tanh()),
        };
        if z < d.zhyd {
            match d.ispec {
                2 | 3 | 5 | 7 => return (lndtotz + d.ln_phi_f + ccor).exp(),
                4 | 10 => {
                    let (nodes, nd, eta) =
                        if d.ispec == 4 { (&NODES_O1, NDO1, &self.eta_o1) } else { (&NODES_NO, NDNO, &self.eta_no) };
                    let mut sz = [[0.0f32; 6]; 5];
                    let iz = bspline(z, nodes, nd, 4, eta, &mut sz);
                    let iz = iz as usize;
                    return dot(&d.cf[iz - 3..=iz], &sz[2][2..6]).exp();
                }
                _ => {}
            }
        }
        // 靜力項
        let mz = pwmp(z, &d.zeta_mi, &d.mi, &d.ami);
        let mut ihyd = mz * vz - d.izref;
        if z > d.zeta_mi[0] && z < d.zeta_mi[4] {
            let i = seg_index(z, &d.zeta_mi);
            ihyd -= d.ami[i] * wz + d.xmi[i];
        } else if z >= d.zeta_mi[4] {
            ihyd -= d.xmi[4];
        }
        let v = d.lndref - ihyd * c.g0divkb + ccor;
        // 理想氣體定律
        v.exp() * d.tref / tnz
    }

    /// 單點計算（msis_calc MSISCALC；輸入已為單精度）。回傳 pymsis 順序：
    /// [質量密度, N2, O2, O, He, H, Ar, N, 異常氧, NO, 溫度]，缺值為 NaN
    #[allow(clippy::too_many_arguments)]
    pub fn calc_f32(&self, day: f32, utsec: f32, z: f32, lat: f32, lon: f32, sfluxavg: f32, sflux: f32, ap: &[f32; 7]) -> [f32; 11] {
        let c = &self.c;
        // 大地高度 → 重力位高度（倍精度）
        let zeta = alt2gph(lat as f64, z as f64) as f32;
        let mut sz = [[0.0f32; 6]; 5];
        let mut iz = 0i32;
        if zeta < ZETAB {
            let kmax = if zeta < ZETAF { 5 } else { 6 };
            iz = bspline(zeta, &NODES_TN, ND + 2, kmax, &self.eta_tn, &mut sz);
        }
        let gf = self.globe(day, utsec, lat, lon, sfluxavg, sflux, ap);
        let tp = self.tfnparm(&gf);
        let dpro: Vec<Dpro> = (2..=10).map(|is| self.dfnparm(is, &gf, &tp)).collect();

        // 該高度溫度
        let tn = if zeta < ZETAB {
            spline_dot(&tp.cf, iz, &sz[2], 3).recip()
        } else {
            tp.tex - (tp.tex - tp.tb0) * (-tp.sigma * (zeta - ZETAB)).exp()
        };

        // 溫度積分項與總數密度
        let delz = zeta - ZETAB;
        let (vz, wz, lndtotz);
        if zeta < ZETAF {
            vz = spline_dot(&tp.beta, iz, &sz[3], 4) + tp.cvs;
            wz = 0.0;
            let lnpz = LNP0 - c.mbarg0divkb * (vz - tp.vzeta0);
            lndtotz = lnpz - (KB * tn).ln();
        } else if zeta < ZETAB {
            let izu = iz as usize;
            vz = dot(&tp.beta[izu - 4..=izu], &sz[3][1..6]) + tp.cvs;
            wz = dot(&tp.gamma[izu - 5..=izu], &sz[4][0..6]) + tp.cvs * delz + tp.cws;
            lndtotz = 0.0;
        } else {
            vz = (delz + (tn / tp.tex).ln() / tp.sigma) / tp.tex + tp.cvb;
            wz = (0.5 * delz * delz + dilog(tp.b * (-tp.sigma * delz).exp(), c) / tp.sigmasq) / tp.tex
                + tp.cvb * delz
                + tp.cwb;
            lndtotz = 0.0;
        }

        // 各物種數密度
        let hrfact = 0.5 * (1.0 + (c.hgamma * (zeta - ZETAGAMMA)).tanh());
        let mut dn = [0.0f32; 10];
        for ispec in 2..=10 {
            dn[ispec - 1] = self.dfnx(zeta, tn, lndtotz, vz, wz, hrfact, &dpro[ispec - 2]);
        }
        // 質量密度（pymsis 修正版：只加總 dn(2:)）
        dn[0] = dot(&dn[1..], &self.masswgt[1..]);

        let mut out = [0.0f32; 11];
        out[..10].copy_from_slice(&dn);
        out[10] = tn;
        for v in out.iter_mut() {
            if *v == DMISSING {
                *v = f32::NAN;
            }
        }
        out
    }
}

/// 有界 spline 內積：Σ coef(i..=iz)·S(j..=0, k)，i = max(iz-back, 0)（對應 tfnx／msiscalc 的邊界處理）。
/// `s_k` 為 s[k-2]（長度 6，索引 l+5）。
#[inline]
fn spline_dot(coef: &[f32], iz: i32, s_k: &[f32; 6], back: i32) -> f32 {
    let i = (iz - back).max(0);
    let j = if iz < back { -iz } else { -back };
    let (a, b) = (i as usize, iz as usize);
    dot(&coef[a..=b], &s_k[(j + 5) as usize..6])
}

/// 分段有效質量剖面所在段（zm(0) < z < zm(4) 時）
#[inline]
fn seg_index(z: f32, zm: &[f32; 5]) -> usize {
    let mut i = 0;
    for i1 in 1..=3 {
        if z < zm[i1] {
            break;
        }
        i = i1;
    }
    i
}

/// 分段線性有效質量（msis_dfn PWMP）
fn pwmp(z: f32, zm: &[f32; 5], m: &[f32; 5], dmdz: &[f32; 5]) -> f32 {
    if z >= zm[4] {
        return m[4];
    }
    if z <= zm[0] {
        return m[0];
    }
    for inode in 0..4 {
        if z < zm[inode + 1] {
            return m[inode] + dmdz[inode] * (z - zm[inode]);
        }
    }
    m[4]
}

// ── 對外介面 ───────────────────────────────────────────────────────────────

/// pymsis 預設 options（全為 1，日均 Ap 模式）
pub const OPTIONS_DAILY: [f32; 25] = [1.0; 25];

/// 風暴模式 options（開關 9 = -1，使用 ap(7) 歷史；atmospheric_drag._storm_options）
pub const OPTIONS_STORM: [f32; 25] = {
    let mut o = [1.0f32; 25];
    o[8] = -1.0;
    o
};

/// 共用模式（第一次呼叫時載入參數）
pub fn model(storm_mode: bool) -> &'static Model {
    static DAILY: OnceLock<Model> = OnceLock::new();
    static STORM: OnceLock<Model> = OnceLock::new();
    if storm_mode {
        STORM.get_or_init(|| Model::new(&OPTIONS_STORM))
    } else {
        DAILY.get_or_init(|| Model::new(&OPTIONS_DAILY))
    }
}

/// UTC 奈秒 → (年積日 1–366, 當日秒)，同 pymsis `create_input`（整數日、秒數截到整秒）
pub fn doy_utsec(t_ns: i64) -> (f64, f64) {
    let secs = t_ns.div_euclid(1_000_000_000);
    let days = secs.div_euclid(86_400);
    let sod = secs - days * 86_400;
    let (y, _, _) = civil_from_days(days);
    let doy = days - days_from_civil(y, 1, 1) + 1;
    (doy as f64, sod as f64)
}

/// 自 1970-01-01 起日數 → 西曆年月日（Howard Hinnant 演算法）
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 同 pymsis `calculate(dates, lons, lats, alts, f107s, f107as, aps, version=2.1)` 單點：
/// 輸入先轉 float32；ap 為 [日均 Ap, 當下 3h ap, -3h, -6h, -9h, 12–33h 平均, 36–57h 平均]，
/// 非風暴模式只用 ap[0]。回傳 11 個輸出（index 0 = 總質量密度 kg/m³，10 = 溫度 K），缺值為 NaN。
#[allow(clippy::too_many_arguments)]
pub fn calculate(t_ns: i64, lon_deg: f64, lat_deg: f64, alt_km: f64, f107: f64, f107a: f64, ap: &[f64; 7], storm_mode: bool) -> [f64; 11] {
    let (doy, utsec) = doy_utsec(t_ns);
    let ap32 = ap.map(|x| x as f32);
    let o = model(storm_mode).calc_f32(
        doy as f32,
        utsec as f32,
        alt_km as f32,
        lat_deg as f32,
        lon_deg as f32,
        f107a as f32,
        f107 as f32,
        &ap32,
    );
    o.map(|x| x as f64)
}

/// 總質量密度（kg/m³），參數同 [`calculate`]
#[allow(clippy::too_many_arguments)]
pub fn mass_density(t_ns: i64, lon_deg: f64, lat_deg: f64, alt_km: f64, f107: f64, f107a: f64, ap: &[f64; 7], storm_mode: bool) -> f64 {
    calculate(t_ns, lon_deg, lat_deg, alt_km, f107, f107a, ap, storm_mode)[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden;
    use serde_json::Value;

    const NAMES: [&str; 11] = ["MASS_DENSITY", "N2", "O2", "O", "HE", "H", "AR", "N", "ANOMALOUS_O", "NO", "TEMPERATURE"];

    /// 回傳各輸出變數的相對誤差（略過 pymsis 為 NaN 者；兩邊皆 NaN 視為一致）
    fn compare(file: &str, storm: bool) -> Vec<Vec<f64>> {
        let p = golden::dir().join(file);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap();
        let pts = v["points"].as_array().unwrap();
        let mut errs = vec![Vec::new(); 11];
        for pt in pts {
            let ap: [f64; 7] = if storm {
                let a = golden::f64s(&pt["ap"]);
                [a[0], a[1], a[2], a[3], a[4], a[5], a[6]]
            } else {
                [pt["ap"].as_f64().unwrap(); 7]
            };
            let out = calculate(
                pt["t_ns"].as_i64().unwrap(),
                pt["lon"].as_f64().unwrap(),
                pt["lat"].as_f64().unwrap(),
                pt["alt_km"].as_f64().unwrap(),
                pt["f107"].as_f64().unwrap(),
                pt["f107a"].as_f64().unwrap(),
                &ap,
                storm,
            );
            let refv = golden::f64s(&pt["out"]);
            for k in 0..11 {
                let (r, x) = (refv[k], out[k]);
                if r.is_nan() {
                    assert!(x.is_nan(), "{file} {}：pymsis 為缺值，Rust = {x:e}", NAMES[k]);
                    continue;
                }
                let rel = if r == 0.0 { x.abs() } else { (x / r - 1.0).abs() };
                errs[k].push(rel);
            }
        }
        errs
    }

    fn summarize(file: &str, errs: &[Vec<f64>]) -> (f64, f64) {
        let mut rho = (0.0, 0.0);
        for (k, e) in errs.iter().enumerate() {
            let mut s = e.clone();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let max = s.last().copied().unwrap_or(0.0);
            let med = if s.is_empty() { 0.0 } else { s[s.len() / 2] };
            let exact = s.iter().filter(|x| **x == 0.0).count();
            eprintln!("{file} {:>12}: n={:4} 完全一致 {:4}  最大 {max:.3e}  中位數 {med:.3e}", NAMES[k], s.len(), exact);
            if k == 0 {
                rho = (max, med);
            }
        }
        rho
    }

    #[test]
    fn matches_pymsis_daily_ap() {
        let errs = compare("msis21.json", false);
        let (max, _) = summarize("msis21.json", &errs);
        assert!(max <= 1e-5, "質量密度最大相對誤差 {max:e} > 1e-5");
        for (k, e) in errs.iter().enumerate() {
            let m = e.iter().cloned().fold(0.0, f64::max);
            assert!(m <= 2e-5, "{} 最大相對誤差 {m:e}", NAMES[k]);
        }
    }

    #[test]
    fn matches_pymsis_storm_ap() {
        let errs = compare("msis21_storm.json", true);
        let (max, _) = summarize("msis21_storm.json", &errs);
        assert!(max <= 1e-5, "質量密度最大相對誤差 {max:e} > 1e-5");
        for (k, e) in errs.iter().enumerate() {
            let m = e.iter().cloned().fold(0.0, f64::max);
            assert!(m <= 2e-5, "{} 最大相對誤差 {m:e}", NAMES[k]);
        }
    }

    #[test]
    fn doy_utsec_matches_numpy() {
        // 2026-12-31T23:59:59.9 → doy 365、86399 s（截到整秒）
        let t = 1_798_761_599_900_000_000i64;
        assert_eq!(doy_utsec(t), (365.0, 86399.0));
        // 2024-02-29T12:00:00 → doy 60
        assert_eq!(doy_utsec(1_709_208_000_000_000_000), (60.0, 43200.0));
    }
}
