//! 已提交状态的只读视图。只有写入主索引成功或从宿主重新加载成功才发布。
//! 读者只持有 Arc，序列化、等待变更均不持有写锁或 watch 的借用。
use crate::{
    domain::{Concurrency, Job, Ledger, Spec},
    patrol::{Health, Patrol},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Versions {
    pub queue: u64,
    pub history: u64,
    pub plans: u64,
    pub members: u64,
    pub patrol_history: u64,
    pub badges: u64,
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Badge {
    pub plan_id: u64,
    pub plan_name: Arc<str>,
    pub health: Option<Health>,
    pub last_at: Option<u64>,
}

impl Badge {
    fn rank(&self) -> (u8, Option<u64>) {
        (
            match self.health {
                Some(h) if h.alarm() => 2,
                Some(_) => 1,
                None => 0,
            },
            self.last_at,
        )
    }
}

#[derive(Default, Serialize)]
pub struct Stats {
    pub total: usize,
    pub alarms: usize,
    pub normal: usize,
    pub review: usize,
    pub pending: usize,
}

pub struct PatrolView {
    pub loaded: bool,
    pub source: Patrol,
    pub badges: HashMap<String, Badge>,
    pub stats: Stats,
    pub waiting: usize,
}

impl PatrolView {
    fn new(source: &Patrol) -> Self {
        let mut badges = HashMap::<String, Badge>::new();
        let mut waiting = 0;
        for plan in &source.plans {
            let name: Arc<str> = Arc::from(plan.config.name.as_str());
            for member in plan.members.iter() {
                waiting += usize::from(member.waiting);
                let item = Badge {
                    plan_id: plan.id,
                    plan_name: Arc::clone(&name),
                    health: member.recent.front().copied(),
                    last_at: member.last_at,
                };
                let id = &member.account.id;
                if badges.get(id).is_none_or(|old| item.rank() > old.rank()) {
                    badges.insert(id.clone(), item);
                }
            }
        }
        let mut stats = Stats {
            total: badges.len(),
            ..Stats::default()
        };
        for badge in badges.values() {
            match badge.health {
                Some(h) if h.alarm() => stats.alarms += 1,
                Some(Health::Normal | Health::Recovered) => stats.normal += 1,
                Some(Health::Watch | Health::Review) => stats.review += 1,
                None => stats.pending += 1,
                _ => {}
            }
        }
        Self {
            loaded: true,
            source: source.clone(),
            badges,
            stats,
            waiting,
        }
    }

    pub fn matches(&self, index: &Patrol) -> bool {
        self.loaded
            && self.source.revision == index.revision
            && self.source.slots == index.slots
            && self.source.history_version == index.history_version
    }
}

pub struct View {
    pub revision: u64,
    pub versions: Versions,
    pub paused: bool,
    pub concurrency: Concurrency,
    pub preferences: Option<Spec>,
    pub pending: Arc<VecDeque<Job>>,
    pub history: Arc<VecDeque<Job>>,
    pub patrol: Arc<PatrolView>,
}

pub struct Views {
    pub epoch: String,
    current: watch::Sender<Option<Arc<View>>>,
    checked: Mutex<Option<Instant>>,
}

impl Default for Views {
    fn default() -> Self {
        let start = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            epoch: format!("{:x}-{:x}", start.as_nanos(), std::process::id()),
            current: watch::Sender::new(None),
            checked: Mutex::default(),
        }
    }
}

impl Views {
    pub fn get(&self) -> Option<Arc<View>> {
        self.current.borrow().clone()
    }

    pub fn fresh(&self) -> bool {
        self.checked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
    }

    pub fn checked(&self, valid: bool) {
        *self
            .checked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = valid.then(Instant::now);
    }

    // 冷启动时主索引已经足够显示手动历史与队列。巡检分页可能仍在加载，
    // 该快照不可作为写操作的成员缓存，也不能覆盖并发提交的完整快照。
    pub fn prime(&self, ledger: &Ledger, revision: u64) -> Arc<View> {
        let mut patrol = PatrolView::new(&ledger.patrol);
        patrol.loaded = ledger.patrol.slots.iter().all(|&s| s == 0)
            && ledger.patrol.history_version == 0
            && !ledger.patrol.active;
        let view = Arc::new(View {
            revision,
            versions: Versions {
                queue: if ledger.patrol.active { 0 } else { revision },
                history: revision,
                ..Versions::default()
            },
            paused: ledger.paused,
            concurrency: ledger.concurrency,
            preferences: ledger.preferences.clone(),
            pending: Arc::new(ledger.pending.clone()),
            history: Arc::new(ledger.history.clone()),
            patrol: Arc::new(patrol),
        });
        if self.current.send_if_modified(|slot| {
            if slot.is_some() {
                return false;
            }
            *slot = Some(Arc::clone(&view));
            true
        }) {
            self.checked(true);
        }
        self.get().unwrap_or(view)
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<Arc<View>>> {
        self.current.subscribe()
    }

    pub fn patrol(&self, index: &Patrol) -> Option<Arc<PatrolView>> {
        self.get()
            .map(|v| Arc::clone(&v.patrol))
            .filter(|p| p.matches(index))
    }

    // 写操作均持有实例变更锁。版本用于缓存失效，破坏性操作仍校验宿主的 revision。
    pub fn publish(&self, ledger: &Ledger, revision: u64) -> Arc<View> {
        let prev = self.get();
        if let Some(view) = &prev
            && view.revision == revision
            && view.patrol.loaded
        {
            return Arc::clone(view);
        }
        let old = prev.as_deref();
        let patrol = self
            .patrol(&ledger.patrol)
            .unwrap_or_else(|| Arc::new(PatrolView::new(&ledger.patrol)));
        let mut versions = old.map_or_else(Versions::default, |v| v.versions);
        let pending = if let Some(v) = old
            && *v.pending == ledger.pending
        {
            Arc::clone(&v.pending)
        } else {
            Arc::new(ledger.pending.clone())
        };
        if old.is_none_or(|v| {
            !Arc::ptr_eq(&pending, &v.pending)
                || v.paused != ledger.paused
                || v.concurrency != ledger.concurrency
                || (!v.patrol.loaded && v.patrol.source.active)
                || v.patrol.waiting != patrol.waiting
                || v.patrol.source.active != patrol.source.active
        }) {
            versions.queue = revision;
        }
        let history = if let Some(v) = old
            && *v.history == ledger.history
        {
            Arc::clone(&v.history)
        } else {
            versions.history = revision;
            Arc::new(ledger.history.clone())
        };
        if old.is_none_or(|v| !Arc::ptr_eq(&v.patrol, &patrol)) {
            versions.plans = revision;
            let old = old.filter(|v| v.patrol.loaded);
            if old.is_none_or(|v| v.patrol.source.history_version != patrol.source.history_version)
            {
                versions.patrol_history = revision;
            }
            if old.is_none_or(|v| v.patrol.badges != patrol.badges) {
                versions.badges = revision;
            }
            if old.is_none_or(|v| {
                !v.patrol
                    .source
                    .plans
                    .iter()
                    .map(|p| (p.id, &p.members))
                    .eq(patrol.source.plans.iter().map(|p| (p.id, &p.members)))
            }) {
                versions.members = revision;
            }
        }
        let view = Arc::new(View {
            revision,
            versions,
            pending,
            history,
            patrol,
            paused: ledger.paused,
            concurrency: ledger.concurrency,
            preferences: ledger.preferences.clone(),
        });
        self.current.send_replace(Some(Arc::clone(&view)));
        self.checked(true);
        view
    }
}
