use tokio_cron_scheduler::{JobScheduler, Job};
use sqlx::PgPool;
use std::sync::Arc;
use crate::services::settlement::reconcile_settlement;
use crate::services::gateways::paystack;

pub struct SchedulerService {
    scheduler: JobScheduler,
    db_pool: Arc<PgPool>,
}

impl SchedulerService {
    pub async fn new(db_pool: Arc<PgPool>) -> Result<Self, Box<dyn std::error::Error>> {
        let scheduler = JobScheduler::new().await?;
        
        Ok(Self {
            scheduler,
            db_pool,
        })
    }

    pub async fn start(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.setup_settlement_jobs().await?;
        self.scheduler.start().await?;
        println!("🕐 Settlement scheduler started");
        Ok(())
    }

    async fn setup_settlement_jobs(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let db_pool = Arc::clone(&self.db_pool);

        // Daily settlement reconciliation at 6 AM
        let daily_reconciliation = Job::new_async("0 6 * * *", move |_uuid, _l| {
            let db = Arc::clone(&db_pool);
            Box::pin(async move {
                println!("🔄 Running daily settlement reconciliation...");
                if let Err(e) = run_daily_reconciliation(&db).await {
                    eprintln!("❌ Daily reconciliation failed: {}", e);
                } else {
                    println!("✅ Daily reconciliation completed");
                }
            })
        })?;

        let db_pool = Arc::clone(&self.db_pool);

        // Hourly settlement fetching from gateways
        let hourly_settlement_fetch = Job::new_async("0 * * * *", move |_uuid, _l| {
            let db = Arc::clone(&db_pool);
            Box::pin(async move {
                println!("📥 Fetching settlements from gateways...");
                if let Err(e) = fetch_gateway_settlements(&db).await {
                    eprintln!("❌ Settlement fetch failed: {}", e);
                } else {
                    println!("✅ Settlement fetch completed");
                }
            })
        })?;

        self.scheduler.add(daily_reconciliation).await?;
        self.scheduler.add(hourly_settlement_fetch).await?;

        println!("📅 Scheduled jobs configured:");
        println!("  - Daily reconciliation: 6:00 AM");
        println!("  - Hourly settlement fetch: Every hour");

        Ok(())
    }

    pub async fn stop(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.scheduler.shutdown().await?;
        println!("🛑 Settlement scheduler stopped");
        Ok(())
    }

    pub async fn trigger_reconciliation(&self) -> Result<(), String> {
        println!("🔄 Manual reconciliation triggered...");
        match run_daily_reconciliation(&self.db_pool).await {
            Ok(_) => {
                println!("✅ Manual reconciliation completed");
                Ok(())
            }
            Err(e) => {
                eprintln!("❌ Manual reconciliation failed: {}", e);
                Err(format!("Reconciliation failed: {}", e))
            }
        }
    }
}

async fn run_daily_reconciliation(db: &PgPool) -> Result<(), String> {
    // Get all pending settlements
    let pending_settlements = sqlx::query_as::<_, crate::db::schema::SettlementRow>(
        "SELECT * FROM settlements WHERE status = 'pending' ORDER BY settlement_date DESC"
    )
    .fetch_all(db)
    .await
    .map_err(|e| format!("Failed to fetch pending settlements: {}", e))?;

    let mut reconciled_count = 0;
    let mut disputed_count = 0;

    for settlement in pending_settlements {
        println!("🔍 Reconciling settlement: {}", settlement.settlement_id);
        
        match reconcile_settlement(db, &settlement.settlement_id).await {
            Ok(summary) => {
                if summary.reconciliation_status.is_reconciled {
                    reconciled_count += 1;
                    println!("✅ Settlement {} reconciled successfully", settlement.settlement_id);
                } else {
                    disputed_count += 1;
                    println!("⚠️ Settlement {} has discrepancies: {:?}", 
                           settlement.settlement_id, summary.reconciliation_status.issues);
                }
            }
            Err(e) => {
                eprintln!("❌ Failed to reconcile settlement {}: {}", settlement.settlement_id, e);
            }
        }
    }

    println!("📊 Reconciliation summary: {} reconciled, {} disputed", reconciled_count, disputed_count);
    Ok(())
}

async fn fetch_gateway_settlements(db: &PgPool) -> Result<(), String> {
    // This would typically call gateway APIs to fetch new settlements
    // For now, we'll implement a placeholder that could be extended
    
    println!("🔍 Checking for new settlements from gateways...");
    
    // Example: Check Paystack for new settlements
    // In a real implementation, you would:
    // 1. Call Paystack settlements API
    // 2. Parse the response
    // 3. Create settlement records for new settlements
    // 4. Link transactions to settlements
    
    // Placeholder implementation
    let settlement_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM settlements WHERE created_at > NOW() - INTERVAL '1 hour'"
    )
    .fetch_one(db)
    .await
    .map_err(|e| format!("Failed to check recent settlements: {}", e))?;

    println!("📈 Found {} settlements created in the last hour", settlement_count);
    
    Ok(())
}

// Manual trigger functions for API endpoints
pub async fn trigger_settlement_fetch(db: &PgPool) -> Result<String, String> {
    fetch_gateway_settlements(db).await?;
    Ok("Settlement fetch completed".to_string())
}

pub async fn trigger_reconciliation(db: &PgPool) -> Result<String, String> {
    run_daily_reconciliation(db).await?;
    Ok("Reconciliation completed".to_string())
}