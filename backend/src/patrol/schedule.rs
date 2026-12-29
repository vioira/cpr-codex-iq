//! 每个计划保存明确的 UTC 偏移。时刻与额度按同一本地日期计算，不依赖宿主所在时区。

use serde::{Deserialize, Serialize};

const MINUTE: i64 = 60_000;
const DAY: i64 = 1440 * MINUTE;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Schedule {
    Interval { hours: u16 },
    Daily { minute: u16 },
    Weekly { weekday: u8, minute: u16 },
}

pub fn day(now: u64, offset: i16) -> i64 {
    (now as i64 + i64::from(offset) * MINUTE).div_euclid(DAY)
}

impl Schedule {
    pub fn valid(&self) -> bool {
        match *self {
            Self::Interval { hours } => (1..=168).contains(&hours),
            Self::Daily { minute } => minute < 1440,
            Self::Weekly { weekday, minute } => (1..=7).contains(&weekday) && minute < 1440,
        }
    }

    // 间隔计划以首次启用时间为锚点。唤醒延迟或宕机只合并成一轮，绝不逐期补跑。
    pub fn next(&self, now: u64, offset: i16, anchor: Option<u64>) -> u64 {
        let (minute, period, extra_days) = match *self {
            Self::Interval { hours } => {
                let period = u64::from(hours) * 3_600_000;
                let start = anchor.unwrap_or(now);
                if start > now {
                    return start;
                }
                return now + period - (now - start) % period;
            }
            Self::Daily { minute } => (minute, DAY, 0),
            Self::Weekly { weekday, minute } => {
                // 1970-01-01 为周四，周一为 1。
                let today = (day(now, offset) + 3).rem_euclid(7) + 1;
                (minute, 7 * DAY, (i64::from(weekday) - today).rem_euclid(7))
            }
        };
        let next = (day(now, offset) + extra_days) * DAY
            + (i64::from(minute) - i64::from(offset)) * MINUTE;
        if next <= now as i64 {
            (next + period) as u64
        } else {
            next as u64
        }
    }
}
