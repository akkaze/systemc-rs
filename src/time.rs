//! 仿真时间：以飞秒（femtosecond）为内部单位的整数值。

use std::fmt;
use std::ops::{Add, Sub};

use systemc_sys as ffi;

/// 仿真时间点或时间间隔，内部以飞秒存储。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    fs: u64,
}

impl Time {
    /// 零时间。
    pub const ZERO: Time = Time { fs: 0 };

    /// 以飞秒构造。
    pub const fn from_fs(fs: u64) -> Time {
        Time { fs }
    }

    /// 以皮秒构造。
    pub fn from_ps(value: f64) -> Time {
        Self::from_seconds(value * 1e-12)
    }

    /// 以纳秒构造。
    pub fn from_ns(value: f64) -> Time {
        Self::from_seconds(value * 1e-9)
    }

    /// 以微秒构造。
    pub fn from_us(value: f64) -> Time {
        Self::from_seconds(value * 1e-6)
    }

    /// 以毫秒构造。
    pub fn from_ms(value: f64) -> Time {
        Self::from_seconds(value * 1e-3)
    }

    /// 以秒构造。
    pub fn from_seconds(value: f64) -> Time {
        let fs = (value * 1e15).round();
        Time {
            fs: if fs.is_finite() && fs > 0.0 {
                fs as u64
            } else {
                0
            },
        }
    }

    /// 飞秒数值。
    pub const fn as_fs(self) -> u64 {
        self.fs
    }

    /// 秒数值。
    pub fn as_seconds(self) -> f64 {
        self.fs as f64 * 1e-15
    }

    /// 转换为给 FFI 使用的 `(数值, 单位)` 形式。
    pub(crate) fn to_ffi(self) -> (f64, ffi::sysc_time_unit) {
        (self.fs as f64, ffi::SYSC_FS)
    }
}

impl Add for Time {
    type Output = Time;

    fn add(self, rhs: Time) -> Time {
        Time {
            fs: self.fs.saturating_add(rhs.fs),
        }
    }
}

impl Sub for Time {
    type Output = Time;

    fn sub(self, rhs: Time) -> Time {
        Time {
            fs: self.fs.saturating_sub(rhs.fs),
        }
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, unit) = if self.fs % 1_000_000_000_000_000 == 0 {
            (self.fs as f64 / 1e15, "s")
        } else if self.fs % 1_000_000_000_000 == 0 {
            (self.fs as f64 / 1e12, "ms")
        } else if self.fs % 1_000_000_000 == 0 {
            (self.fs as f64 / 1e9, "us")
        } else if self.fs % 1_000_000 == 0 {
            (self.fs as f64 / 1e6, "ns")
        } else if self.fs % 1_000 == 0 {
            (self.fs as f64 / 1e3, "ps")
        } else {
            (self.fs as f64, "fs")
        };
        write!(f, "{value} {unit}")
    }
}
