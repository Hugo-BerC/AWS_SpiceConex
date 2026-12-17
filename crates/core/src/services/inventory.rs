//! `InventoryService`: resources of an AWS Config aggregator through advanced query (ADR-0017).
//! Read-only (Inspect). It owns its own `ContextService`, because the aggregator lives in the
//! delegated administrator account, which is usually not the account of the main context. A
//! change of that context clears every loaded row and drops late results (generation check).
//! Loaded rows stay here, capped, so the screen gets only the projected columns it shows.
use super::context::ContextService;
use crate::domain::context::{Context, Generation};
use crate::domain::inventory::{
    field_keys, validate_aggregator_name, validate_field, Aggregator, CountFilter, CountGroup,
    InventoryRow, QuerySpec, ResourceCount, ResourceKey, DEFAULT_ROW_LIMIT, MAX_FIELDS,
    MAX_ROW_LIMIT, MIN_ROW_LIMIT, PAGE_SIZE,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// One loaded row with the chosen columns projected. `index` addresses the row for the detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedRow {
    pub index: usize,
    pub key: ResourceKey,
    pub availability_zone: Option<String>,
    pub created: Option<String>,
    pub arn: Option<String>,
    pub tags: Vec<(String, String)>,
    pub values: Vec<Option<String>>,
}

/// What the screen shows of the loaded result.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListingView {
    /// Identifies the listing: several can stay open (one per tab) and ctivate switches.
    pub id: u32,
    pub aggregator: String,
    pub query: String,
    pub rows: Vec<ProjectedRow>,
    pub fields: Vec<String>,
    pub field_keys: Vec<String>,
    /// AWS has more pages and the cap is not reached.
    pub more: bool,
    /// The row cap stopped the loading.
    pub capped: bool,
    pub limit: u32,
    /// Results that were not a JSON object with a resource ID.
    pub skipped: usize,
    pub calls: u64,
}

/// The configuration item of one row. `note` says why it came from the query result instead.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemView {
    pub item: Value,
    pub from_query: bool,
    pub note: Option<String>,
    pub calls: u64,
}

#[derive(Default)]
struct Loaded {
    /// 0 means no listing yet.
    id: u32,
    /// Generation of the inventory context the rows belong to.
    generation: Option<Generation>,
    /// Bumped by every run and context change, so a late page is dropped.
    epoch: u64,
    aggregator: String,
    query: String,
    rows: Vec<InventoryRow>,
    next_token: Option<String>,
    limit: u32,
    skipped: usize,
}

pub struct InventoryService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
    state: Mutex<Loaded>,
    /// Earlier listings of this context, switched in by ctivate.
    parked: Mutex<Vec<Loaded>>,
    next_id: AtomicU64,
    next_epoch: AtomicU64,
    calls: AtomicU64,
}

/// Call `$e` (which uses `$scope`), refresh the credentials once on a credential error, and
/// return the result with the generation it ran under. Fails when the context changed meanwhile.
macro_rules! call {
    ($self:ident, $scope:ident => $e:expr) => {{
        let mut session = $self.ctx.session().await?;
        $self.calls.fetch_add(1, Ordering::SeqCst);
        let mut r = {
            let $scope = session.scope();
            $e.await
        };
        if matches!(&r, Err(e) if e.kind == ErrorKind::CredentialError) {
            session = $self.ctx.refresh().await?;
            $self.calls.fetch_add(1, Ordering::SeqCst);
            r = {
                let $scope = session.scope();
                $e.await
            };
        }
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        (r, session.context.generation)
    }};
}

/// Listings kept besides the current one (the screen allows 10 tabs).
const MAX_PARKED: usize = 9;

fn check_fields(fields: &[String]) -> Result<(), AppError> {
    if fields.len() > MAX_FIELDS {
        return Err(AppError::validation("Too many columns"));
    }
    fields.iter().try_for_each(|f| validate_field(f))
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> InventoryService<A, C, S, K> {
    /// `ctx` must be a context service of its own, not the one of the main context bar.
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>) -> Self {
        Self {
            ctx,
            aws,
            state: Mutex::new(Loaded::default()),
            parked: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(0),
            next_epoch: AtomicU64::new(0),
            calls: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Loaded> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn calls(&self) -> u64 {
        self.calls.load(Ordering::SeqCst)
    }

    fn clear(&self) {
        self.parked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        let mut st = self.lock();
        let epoch = self.next_epoch.fetch_add(1, Ordering::SeqCst) + 1;
        *st = Loaded {
            epoch,
            ..Loaded::default()
        };
    }

    pub async fn list_profiles(&self) -> Result<Vec<crate::ports::ProfileInfo>, AppError> {
        self.ctx.list_profiles().await
    }

    /// Select the aggregator account. Clears every loaded row and the call counter first.
    pub async fn select_context(&self, profile: &str, region: &str) -> Result<Context, AppError> {
        self.clear();
        self.calls.store(0, Ordering::SeqCst);
        let ctx = self.ctx.select_context(profile, region).await?;
        self.lock().generation = Some(ctx.generation);
        Ok(ctx)
    }

    pub fn current(&self) -> Option<Context> {
        self.ctx.current()
    }

    /// Every aggregator of the account and region, sorted by name.
    pub async fn aggregators(&self) -> Result<(Vec<Aggregator>, u64), AppError> {
        let (r, _) = call!(self, scope => self.aws.describe_config_aggregators(&scope));
        let mut items = r?;
        items.sort_by(|a, b| a.name.cmp(&b.name));
        Ok((items, self.calls()))
    }

    /// Discovered resource counts of the aggregator, grouped by `group`, sorted by key.
    pub async fn counts(
        &self,
        aggregator: &str,
        group: CountGroup,
        filter: &CountFilter,
    ) -> Result<(Vec<ResourceCount>, u64), AppError> {
        validate_aggregator_name(aggregator)?;
        let (r, _) = call!(self, scope => self.aws.aggregate_resource_counts(&scope, aggregator, group, filter));
        let mut items = r?;
        items.sort_by(|a, b| a.key.cmp(&b.key));
        Ok((items, self.calls()))
    }

    /// Start a listing: drop the previous rows and load the first page.
    pub async fn run(
        &self,
        aggregator: &str,
        spec: &QuerySpec,
        limit: Option<u32>,
        fields: &[String],
    ) -> Result<ListingView, AppError> {
        validate_aggregator_name(aggregator)?;
        check_fields(fields)?;
        let limit = limit.unwrap_or(DEFAULT_ROW_LIMIT);
        if !(MIN_ROW_LIMIT..=MAX_ROW_LIMIT).contains(&limit) {
            return Err(AppError::validation(
                "The row limit must be between 100 and 20000",
            ));
        }
        self.drop_if_stale();
        let query = spec.sql();
        let epoch = {
            let mut st = self.lock();
            let generation = st.generation;
            let epoch = self.next_epoch.fetch_add(1, Ordering::SeqCst) + 1;
            let id =
                u32::try_from(self.next_id.fetch_add(1, Ordering::SeqCst) + 1).unwrap_or(u32::MAX);
            let old = std::mem::replace(
                &mut *st,
                Loaded {
                    id,
                    generation,
                    epoch,
                    aggregator: aggregator.to_owned(),
                    query: query.clone(),
                    limit,
                    ..Loaded::default()
                },
            );
            drop(st);
            self.park(old);
            epoch
        };
        self.fetch(epoch, aggregator, &query, None).await?;
        self.view(fields)
    }

    /// Keep an earlier listing for ctivate. At most MAX_PARKED: the oldest is dropped.
    fn park(&self, old: Loaded) {
        if old.id == 0 {
            return;
        }
        let mut p = self.parked.lock().unwrap_or_else(|e| e.into_inner());
        p.push(old);
        while p.len() > MAX_PARKED {
            let oldest = p
                .iter()
                .enumerate()
                .min_by_key(|(_, l)| l.id)
                .map(|(i, _)| i);
            if let Some(i) = oldest {
                p.remove(i);
            }
        }
    }

    /// Make listing id the current one (more, view and item act on it) and return it.
    pub fn activate(&self, id: u32, fields: &[String]) -> Result<ListingView, AppError> {
        check_fields(fields)?;
        self.drop_if_stale();
        if self.lock().id != id {
            let found = {
                let mut p = self.parked.lock().unwrap_or_else(|e| e.into_inner());
                p.iter().position(|l| l.id == id).map(|i| p.remove(i))
            };
            let Some(found) = found else {
                return Err(AppError::validation("Unknown listing"));
            };
            let old = std::mem::replace(&mut *self.lock(), found);
            self.park(old);
        }
        self.view(fields)
    }

    /// Load the next page of the current listing, up to the row cap.
    pub async fn more(&self, fields: &[String]) -> Result<ListingView, AppError> {
        check_fields(fields)?;
        let (epoch, aggregator, query, token, room) = {
            let st = self.lock();
            let Some(token) = st.next_token.clone() else {
                return Err(AppError::validation("No more results"));
            };
            (
                st.epoch,
                st.aggregator.clone(),
                st.query.clone(),
                token,
                st.rows.len() < st.limit as usize,
            )
        };
        if !room {
            return Err(AppError::validation("The row limit is reached"));
        }
        self.fetch(epoch, &aggregator, &query, Some(&token)).await?;
        self.view(fields)
    }

    async fn fetch(
        &self,
        epoch: u64,
        aggregator: &str,
        query: &str,
        token: Option<&str>,
    ) -> Result<(), AppError> {
        let (r, generation) = call!(self, scope => self.aws.select_aggregate_resource_config(
            &scope, aggregator, query, PAGE_SIZE, token
        ));
        let page = r?;
        let mut st = self.lock();
        if st.epoch != epoch || st.generation != Some(generation) {
            return Err(AppError::cancelled());
        }
        let room = (st.limit as usize).saturating_sub(st.rows.len());
        let mut parsed = Vec::with_capacity(page.results.len().min(room));
        for s in &page.results {
            match InventoryRow::from_json(s) {
                Some(r) => parsed.push(r),
                None => st.skipped += 1,
            }
        }
        parsed.truncate(room);
        st.rows.extend(parsed);
        st.next_token = page.next_token.filter(|t| !t.is_empty());
        Ok(())
    }

    /// The loaded rows with `fields` projected. No AWS call.
    pub fn view(&self, fields: &[String]) -> Result<ListingView, AppError> {
        check_fields(fields)?;
        self.drop_if_stale();
        let st = self.lock();
        let capped = st.rows.len() >= st.limit as usize && st.limit > 0;
        Ok(ListingView {
            id: st.id,
            aggregator: st.aggregator.clone(),
            query: st.query.clone(),
            rows: st
                .rows
                .iter()
                .enumerate()
                .map(|(index, r)| ProjectedRow {
                    index,
                    key: r.key.clone(),
                    availability_zone: r.availability_zone.clone(),
                    created: r.created.clone(),
                    arn: r.arn.clone(),
                    tags: r.tags.clone(),
                    values: fields.iter().map(|f| r.project(f)).collect(),
                })
                .collect(),
            fields: fields.to_vec(),
            field_keys: field_keys(&st.rows),
            more: st.next_token.is_some() && !capped,
            capped: capped && st.next_token.is_some(),
            limit: st.limit,
            skipped: st.skipped,
            calls: self.calls(),
        })
    }

    /// The full configuration item of loaded row `index`. When Config refuses it (denied, not
    /// discovered, oversized), the row from the query is shown with the reason.
    pub async fn item(&self, index: usize) -> Result<ItemView, AppError> {
        self.drop_if_stale();
        let (aggregator, row, epoch) = {
            let st = self.lock();
            let row = st
                .rows
                .get(index)
                .cloned()
                .ok_or_else(|| AppError::validation("Unknown row"))?;
            (st.aggregator.clone(), row, st.epoch)
        };
        let (r, _) = call!(self, scope => self.aws.get_aggregate_resource_config(&scope, &aggregator, &row.key));
        if self.lock().epoch != epoch {
            return Err(AppError::cancelled());
        }
        match r {
            Ok(item) => Ok(ItemView {
                item,
                from_query: false,
                note: None,
                calls: self.calls(),
            }),
            Err(e) if matches!(e.kind, ErrorKind::Cancelled | ErrorKind::CredentialError) => Err(e),
            Err(e) => {
                let why = if e.kind == ErrorKind::AccessDenied {
                    "This identity cannot call config:GetAggregateResourceConfig".to_owned()
                } else {
                    e.user_message.clone()
                };
                Ok(ItemView {
                    item: row.as_item(),
                    from_query: true,
                    note: Some(format!(
                        "{why}. Shown from the query result: relationships and supplementary configuration are missing."
                    )),
                    calls: self.calls(),
                })
            }
        }
    }

    /// Rows of an older inventory context are dropped before anything reads them.
    fn drop_if_stale(&self) {
        let current = self.ctx.current().map(|c| c.generation);
        let stale = self.lock().generation != current;
        if stale {
            self.clear();
            self.lock().generation = current;
        }
    }
}
