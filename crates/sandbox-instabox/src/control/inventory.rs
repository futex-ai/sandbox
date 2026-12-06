//! Machine inventory pagination with a whole-list budget.

use std::{collections::HashSet, time::Duration};

use serde::Deserialize;

use crate::{
    error::{Error, Result},
    transport::{identifiers::valid_machine_id, request::InstaboxRoute},
};

use super::{
    client::ReqwestInstaboxControlApi,
    machine::{Machine, MachineMetadata},
};

const PAGE_SIZE: u32 = 100;
const MAX_PAGES: usize = 100;
const LIST_BUDGET: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MachinePage {
    machines: Vec<Machine>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    next_cursor: Option<String>,
}

pub(super) async fn list(
    client: &ReqwestInstaboxControlApi,
    metadata: MachineMetadata,
) -> Result<Vec<Machine>> {
    match tokio::time::timeout(LIST_BUDGET, list_pages(client, metadata)).await {
        Ok(result) => result,
        Err(_) => Err(Error::Unavailable),
    }
}

async fn list_pages(
    client: &ReqwestInstaboxControlApi,
    metadata: MachineMetadata,
) -> Result<Vec<Machine>> {
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut cursors = HashSet::new();
    let mut ids = HashSet::new();
    for _ in 0..MAX_PAGES {
        let page: MachinePage = client
            .read(InstaboxRoute::ListMachines {
                metadata: metadata.clone(),
                cursor,
                limit: Some(PAGE_SIZE),
            })
            .await?;
        if page.machines.len() > PAGE_SIZE as usize {
            return Err(Error::InvalidResponse);
        }
        for machine in page.machines {
            if !valid_machine_id(&machine.id) {
                return Err(Error::InvalidResponse);
            }
            if !ids.insert(machine.id.clone()) {
                return Err(Error::InvalidPagination);
            }
            rows.push(machine);
        }
        let Some(next) = page.next_cursor else {
            return Ok(rows);
        };
        if !cursors.insert(next.clone()) {
            return Err(Error::InvalidPagination);
        }
        cursor = Some(next);
    }
    Err(Error::InvalidPagination)
}
