//! 零依赖确定性属性测试（PBT）引擎（仅 `#[cfg(test)]` 编译）。
//! 支持 `PBT_SEED` 与 `PBT_CASES` 环境变量复现任意失败用例。

#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn bool(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }

    pub fn usize(&mut self, max_exclusive: usize) -> usize {
        if max_exclusive == 0 {
            0
        } else {
            (self.next_u64() as usize) % max_exclusive
        }
    }

    pub fn i64_range(&mut self, lo: i64, hi_inclusive: i64) -> i64 {
        if hi_inclusive <= lo {
            return lo;
        }
        let span = (hi_inclusive as i128 - lo as i128 + 1) as u128;
        (lo as i128 + (self.next_u64() as u128 % span) as i128) as i64
    }

    pub fn i32_range(&mut self, lo: i32, hi_inclusive: i32) -> i32 {
        self.i64_range(lo as i64, hi_inclusive as i64) as i32
    }

    pub fn f32_range(&mut self, lo: f32, hi: f32) -> f32 {
        let u = ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32);
        lo + (hi - lo) * u
    }

    /// 含 NaN / +Inf / -Inf / -0.0 特殊值的对抗性浮点生成器。
    pub fn nasty_f32(&mut self, lo: f32, hi: f32) -> f32 {
        match self.usize(16) {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => f32::NEG_INFINITY,
            3 => -0.0,
            4 => 0.0,
            5 => lo,
            6 => hi,
            _ => self.f32_range(lo, hi),
        }
    }

    pub fn opt_nasty_f32(&mut self, lo: f32, hi: f32) -> Option<f32> {
        if self.usize(4) == 0 {
            None
        } else {
            Some(self.nasty_f32(lo, hi))
        }
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.usize(items.len())]
    }

    /// 含 ASCII、大小写展开字符（如 `İ`）、CJK、emoji、换行与空白的对抗性 Unicode 字符串。
    pub fn unicode_string(&mut self, max_chars: usize) -> String {
        const TOKENS: &[char] = &[
            'a', 'A', 'z', '0', ' ', '\n', '\t', '_', '%', '\\', '/', '.', '"', '\'',
            'İ', 'ß', 'ﬁ', '猫', '狗', '照', '片', '发', '票', '取', '件', '码', '📷', '✨',
        ];
        let len = self.usize(max_chars + 1);
        let mut s = String::with_capacity(len * 2);
        for _ in 0..len {
            s.push(*self.pick(TOKENS));
        }
        s
    }

    pub fn path_segment(&mut self) -> String {
        const SEGS: &[&str] = &[
            "2026_05", "2026X05", "100%RAW", "1000RAW", "旅拍", "Photos", "photos",
            "day1", ".", "..", "a\\b", "精选", "sub_dir", "dir0",
        ];
        (*self.pick(SEGS)).to_string()
    }
}

pub fn check_prop(name: &str, default_cases: usize, mut f: impl FnMut(&mut Rng, usize)) {
    let seed = std::env::var("PBT_SEED")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0xCAFE_BABE_1337_2026);
    let cases = std::env::var("PBT_CASES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(default_cases);

    let mut rng = Rng::new(seed ^ hash_name(name));
    for case_idx in 0..cases {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            f(&mut rng, case_idx);
        }));
        if let Err(err) = result {
            panic!(
                "PBT `{name}` FAILED at case={case_idx} (seed={seed}; rerun with PBT_SEED={seed}): {:?}",
                err.downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| err.downcast_ref::<&str>().copied())
                    .unwrap_or("<non-string panic>")
            );
        }
    }
}

fn hash_name(s: &str) -> u64 {
    let mut h = 14695981039346656037u64;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}
