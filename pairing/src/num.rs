//! `exp`, `ln`, `pow` and the digamma function from `+ - × ÷`, `floor` and
//! bit moves only, so a native build and a wasm32 build return the same bits.
//!
//! ```text
//! exp(1.0)        2.718281828459045    within 1 ulp of f64::exp
//! ln(10.0)        2.302585092994046    within 1 ulp of f64::ln
//! pow(0.25, 0.5)  0.5                  exp(y · ln x), within 1e-13 of f64::powf on (1e-30, 1e3)
//! digamma(1.0)   -0.5772156649015329   (−γ)
//! ```
//!
//! `f64::exp` and `f64::ln` call the platform's libm, whose last bit differs
//! between glibc, macOS and wasm's bundled libm; links decided by comparing
//! two posteriors would then differ too.

// ln 2 split so k·LN2_HI is exact for every k exp meets (fdlibm's pair).
const LN2_HI: f64 = f64::from_bits(0x3fe6_2e42_fee0_0000);
const LN2_LO: f64 = f64::from_bits(0x3dea_39ef_3579_3c76);
const INV_LN2: f64 = std::f64::consts::LOG2_E;
const SQRT2: f64 = std::f64::consts::SQRT_2;

/// 2^i for i in -1022..=1023.
fn pow2(i: i64) -> f64 {
    f64::from_bits(((i + 1023) as u64) << 52)
}

pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941_1 {
        return 0.0;
    }
    let k = (x * INV_LN2 + 0.5).floor();
    let r = (x - k * LN2_HI) - k * LN2_LO;
    // Taylor to r^13 / 13!: |r| <= 0.35, so the tail is below 1e-17.
    let mut p = 1.0;
    for d in (1..=13).rev() {
        p = 1.0 + p * r / d as f64;
    }
    let k = k as i64;
    if k < -1022 {
        p * pow2(k + 1000) * pow2(-1000)
    } else if k > 1023 {
        p * pow2(k - 1000) * pow2(1000)
    } else {
        p * pow2(k)
    }
}

pub fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let (mut bits, mut adj) = (x.to_bits(), 0i64);
    if bits >> 52 == 0 {
        bits = (x * pow2(54)).to_bits();
        adj = -54;
    }
    let mut e = ((bits >> 52) & 0x7ff) as i64 - 1023 + adj;
    let mut m = f64::from_bits((bits & ((1u64 << 52) - 1)) | (1023u64 << 52));
    if m > SQRT2 {
        m /= 2.0;
        e += 1;
    }
    // ln m = 2 atanh(s), s = (m−1)/(m+1), |s| <= 0.1716: odd terms to s^23.
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let mut p = 0.0;
    for d in (1..=11).rev() {
        p = s2 * (1.0 / (2 * d + 1) as f64 + p);
    }
    let lnm = 2.0 * s * (1.0 + p);
    let e = e as f64;
    e * LN2_HI + (lnm + e * LN2_LO)
}

/// x^y for x ≥ 0, as exp(y · ln x); 0^y is 0 for y > 0. The relative error
/// grows with |y · ln x|: about 1e-14 at 100.
pub fn pow(x: f64, y: f64) -> f64 {
    if y == 0.0 {
        return 1.0;
    }
    if x == 0.0 {
        return if y > 0.0 { 0.0 } else { f64::INFINITY };
    }
    exp(y * ln(x))
}

/// ψ(x) for x > 0: shift up by the recurrence, then the asymptotic series.
pub fn digamma(mut x: f64) -> f64 {
    let mut r = 0.0;
    while x < 6.0 {
        r -= 1.0 / x;
        x += 1.0;
    }
    let f = 1.0 / (x * x);
    r + ln(x)
        - 0.5 / x
        - f * (1.0 / 12.0 - f * (1.0 / 120.0 - f * (1.0 / 252.0 - f * (1.0 / 240.0 - f / 132.0))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ulps(a: f64, b: f64) -> u64 {
        if a == b {
            return 0;
        }
        (a.to_bits() as i64 - b.to_bits() as i64).unsigned_abs()
    }

    #[test]
    fn exp_tracks_libm() {
        let mut worst = 0;
        let mut x = -740.0;
        while x < 709.0 {
            worst = worst.max(ulps(exp(x), x.exp()));
            x += 0.0137;
        }
        for x in [-1e-300, 0.0, 1e-300, 1e-10, -0.5, 0.5, 1.0, -1.0] {
            worst = worst.max(ulps(exp(x), x.exp()));
        }
        assert!(worst <= 2, "exp is {worst} ulps from libm");
        assert_eq!(exp(f64::NEG_INFINITY), 0.0);
        assert_eq!(exp(800.0), f64::INFINITY);
    }

    #[test]
    fn ln_tracks_libm() {
        let mut worst = 0;
        let mut x = 1e-310;
        while x < 1e300 {
            worst = worst.max(ulps(ln(x), x.ln()));
            x *= 1.37;
        }
        for x in [0.5, 1.0, 1.0 + 1e-12, 2.0, 10.0, std::f64::consts::E] {
            worst = worst.max(ulps(ln(x), x.ln()));
        }
        assert!(worst <= 2, "ln is {worst} ulps from libm");
        assert_eq!(ln(1.0), 0.0);
        assert!(ln(-1.0).is_nan());
    }

    #[test]
    fn pow_tracks_libm() {
        let mut x = 1e-30;
        while x < 1e3 {
            for y in [0.3, 0.5, 0.65, 0.9, 1.0, 2.0] {
                let (a, b) = (pow(x, y), x.powf(y));
                assert!((a - b).abs() <= 1e-13 * b, "pow({x}, {y}) = {a}, libm {b}");
            }
            x *= 3.7;
        }
        assert_eq!(pow(0.0, 0.3), 0.0);
        assert_eq!(pow(0.7, 0.0), 1.0);
        assert_eq!(pow(0.25, 0.5), 0.5);
    }

    #[test]
    fn digamma_at_one_is_minus_euler_gamma() {
        assert!((digamma(1.0) + 0.577_215_664_901_532_9).abs() < 1e-10);
        // ψ(x + 1) = ψ(x) + 1/x; the series stops at x^-10, so ~1e-11 off.
        for x in [0.3, 2.5, 7.0, 40.0] {
            assert!((digamma(x + 1.0) - digamma(x) - 1.0 / x).abs() < 1e-10);
        }
    }
}
