//! Live account eligibility for the configured provider size.

use sandbox_interface::{ResourceAmount, ResourceUnit, SandboxAccountCapacity};

use super::support::{LIVE_SIZE, LiveStage, run_live};

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_account_capacity_offers_the_live_size() {
    run_live("InstaBox account capacity", async |case| {
        let offers = case
            .backend
            .account_capacity()
            .await
            .stage("read account capacity")?;
        let sizes: Vec<_> = offers
            .iter()
            .map(|offer| offer.provider_size.as_str())
            .collect();
        eprintln!("InstaBox offered sizes: {}", sizes.join(", "));
        let resources = &offers
            .iter()
            .find(|offer| offer.provider_size == LIVE_SIZE)
            .expect("account capacity must offer 2vcpu-4096mib")
            .resources;
        assert_eq!(resources.vcpus, 2);
        assert_eq!(
            resources.memory,
            ResourceAmount {
                amount: 4096,
                unit: ResourceUnit::Mebibytes
            }
        );
        assert_eq!(resources.disk.unit, ResourceUnit::Gibibytes);
        assert!(
            resources.disk.amount > 0,
            "the live size must offer persistent disk"
        );
        eprintln!("InstaBox {LIVE_SIZE} disk: {} GiB", resources.disk.amount);
        Ok(())
    })
    .await;
}
