//! Bounded cursor traversal for provider inventory APIs.

use std::collections::HashSet;

use crate::error::{Error, Result};

use super::{
    ReqwestE2bControlApi,
    helpers::{
        map_listed_sandbox, metadata_query, valid_provider_identity, valid_sandbox_identity,
    },
    http::Method,
    types::{
        ControlSandbox, ControlSnapshot, ListedSandboxBody, SandboxMetadata, SnapshotInfoBody,
        SnapshotNameFilter,
    },
};

const PAGE_SIZE: &str = "100";
const MAX_INVENTORY_PAGES: usize = 1_000;

pub(super) async fn list_sandboxes(
    client: &ReqwestE2bControlApi,
    metadata: SandboxMetadata,
) -> Result<Vec<ControlSandbox>> {
    let metadata = metadata_query(&metadata);
    let mut pagination = Pagination::default();
    let mut result = Vec::new();
    loop {
        let path = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("metadata", &metadata);
            query.append_pair("limit", PAGE_SIZE);
            pagination.append(&mut query);
            format!("/v2/sandboxes?{}", query.finish())
        };
        let (rows, next): (Vec<ListedSandboxBody>, _) = client
            .json_page(Method::Get, path, None, &[200], false)
            .await?;
        for row in rows {
            if !valid_sandbox_identity(&row.sandbox_id) {
                return Err(Error::Unavailable);
            }
            result.push(map_listed_sandbox(row));
        }
        if !pagination.advance(next)? {
            return Ok(result);
        }
    }
}

pub(super) async fn list_snapshots(
    client: &ReqwestE2bControlApi,
    sandbox_id: &str,
    filter: SnapshotNameFilter<'_>,
) -> Result<Vec<ControlSnapshot>> {
    let valid_filter = match filter {
        SnapshotNameFilter::Exact(name) | SnapshotNameFilter::CorrelationPrefix(name) => {
            !name.is_empty()
        }
        SnapshotNameFilter::Inspection {
            correlation_prefix,
            legacy_alias,
        } => !correlation_prefix.is_empty() && !legacy_alias.is_empty(),
    };
    if sandbox_id.is_empty() || !valid_filter {
        return Err(Error::InvalidRequest);
    }
    let mut pagination = Pagination::default();
    let mut result = Vec::new();
    loop {
        let path = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("sandboxID", sandbox_id);
            query.append_pair("limit", PAGE_SIZE);
            pagination.append(&mut query);
            format!("/snapshots?{}", query.finish())
        };
        let (rows, next): (Vec<SnapshotInfoBody>, _) = client
            .json_page(Method::Get, path, None, &[200], false)
            .await?;
        for row in rows {
            if !valid_provider_identity(&row.snapshot_id) {
                return Err(Error::Unavailable);
            }
            if snapshot_has_name(&row, filter) {
                result.push(ControlSnapshot {
                    snapshot_id: row.snapshot_id,
                });
            }
        }
        if !pagination.advance(next)? {
            return Ok(result);
        }
    }
}

#[derive(Default)]
struct Pagination {
    next_token: Option<String>,
    seen: HashSet<String>,
    pages: usize,
}

impl Pagination {
    fn append(&self, query: &mut url::form_urlencoded::Serializer<'_, String>) {
        if let Some(next_token) = &self.next_token {
            query.append_pair("nextToken", next_token);
        }
    }

    fn advance(&mut self, next_token: Option<String>) -> Result<bool> {
        self.pages += 1;
        let Some(next_token) = next_token else {
            return Ok(false);
        };
        if self.pages >= MAX_INVENTORY_PAGES || !self.seen.insert(next_token.clone()) {
            return Err(Error::InvalidPagination);
        }
        self.next_token = Some(next_token);
        Ok(true)
    }
}

/// Tests whether a returned snapshot name has an alias that matches the filter.
pub(super) fn snapshot_has_name(
    snapshot: &SnapshotInfoBody,
    filter: SnapshotNameFilter<'_>,
) -> bool {
    snapshot.names.iter().any(|name| {
        let leaf = name
            .rsplit_once('/')
            .map_or(name.as_str(), |(_, leaf)| leaf);
        let alias = leaf.split_once(':').map_or(leaf, |(alias, _)| alias);
        match filter {
            SnapshotNameFilter::Exact(expected) => alias == expected,
            SnapshotNameFilter::CorrelationPrefix(prefix) => matches_correlation(alias, prefix),
            SnapshotNameFilter::Inspection {
                correlation_prefix,
                legacy_alias,
            } => alias == legacy_alias || matches_correlation(alias, correlation_prefix),
        }
    })
}

fn matches_correlation(alias: &str, prefix: &str) -> bool {
    alias.strip_prefix(prefix).is_some_and(|operation| {
        operation.len() == 32
            && operation
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}
