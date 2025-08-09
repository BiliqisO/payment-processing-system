use csv::ReaderBuilder;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::HashMap;
use chrono::{NaiveDateTime, NaiveDate};
use crate::db::schema::{SettlementRow, TransactionRow};
use crate::services::settlement::{create_settlement, CreateSettlementRequest};
use walkdir::WalkDir;
use std::path::Path;

#[derive(Debug, Deserialize, Serialize)]
pub struct CsvSettlementRecord {
    pub settlement_id: String,
    pub gateway: String,
    pub amount: f64,
    pub currency: String,
    pub fee: f64,
    pub settlement_date: String, // Will be parsed to NaiveDateTime
    pub transaction_refs: String, // Comma-separated transaction references
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CsvTransactionRecord {
    pub reference: String,
    pub amount: f64,
    pub status: String,
    pub gateway: String,
    pub settlement_id: Option<String>,
    pub transaction_date: String,
}

#[derive(Debug, Serialize)]
pub struct ReconciliationReport {
    pub total_csv_settlements: usize,
    pub total_db_settlements: usize,
    pub matched_settlements: usize,
    pub unmatched_csv_settlements: Vec<String>,
    pub unmatched_db_settlements: Vec<String>,
    pub discrepancies: Vec<SettlementDiscrepancy>,
    pub new_settlements_created: usize,
    pub updated_settlements: usize,
}

#[derive(Debug, Serialize)]
pub struct SettlementDiscrepancy {
    pub settlement_id: String,
    pub field: String,
    pub csv_value: String,
    pub db_value: String,
    pub variance: Option<f64>,
}

pub struct ReconciliationEngine {
    db_pool: PgPool,
}

impl ReconciliationEngine {
    pub fn new(db_pool: PgPool) -> Self {
        Self { db_pool }
    }

    pub async fn reconcile_from_csv(&self, csv_path: &str) -> Result<ReconciliationReport, String> {
        println!("📄 Starting CSV reconciliation from: {}", csv_path);
        
        // Parse CSV settlements
        let csv_settlements = self.parse_settlement_csv(csv_path).await?;
        println!("📊 Parsed {} settlements from CSV", csv_settlements.len());

        // Get DB settlements for comparison
        let db_settlements = self.get_db_settlements().await?;
        println!("💾 Found {} settlements in database", db_settlements.len());

        // Perform reconciliation
        let report = self.compare_settlements(csv_settlements, db_settlements).await?;
        
        println!("✅ Reconciliation completed. Report generated.");
        Ok(report)
    }

    pub async fn process_settlement_directory(&self, dir_path: &str) -> Result<Vec<ReconciliationReport>, String> {
        let mut reports = Vec::new();
        
        println!("📁 Processing settlement files in directory: {}", dir_path);
        
        for entry in WalkDir::new(dir_path).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("csv") {
                println!("📄 Processing file: {}", path.display());
                match self.reconcile_from_csv(&path.to_string_lossy()).await {
                    Ok(report) => {
                        reports.push(report);
                        println!("✅ Successfully processed: {}", path.display());
                    }
                    Err(e) => {
                        eprintln!("❌ Failed to process {}: {}", path.display(), e);
                    }
                }
            }
        }

        println!("📊 Processed {} CSV files", reports.len());
        Ok(reports)
    }

    async fn parse_settlement_csv(&self, csv_path: &str) -> Result<Vec<CsvSettlementRecord>, String> {
        let mut reader = ReaderBuilder::new()
            .has_headers(true)
            .from_path(csv_path)
            .map_err(|e| format!("Failed to open CSV file: {}", e))?;

        let mut settlements = Vec::new();
        
        for result in reader.deserialize() {
            let record: CsvSettlementRecord = result
                .map_err(|e| format!("Failed to parse CSV record: {}", e))?;
            settlements.push(record);
        }

        Ok(settlements)
    }

    async fn get_db_settlements(&self) -> Result<HashMap<String, SettlementRow>, String> {
        let settlements = sqlx::query_as::<_, SettlementRow>(
            "SELECT * FROM settlements ORDER BY created_at DESC"
        )
        .fetch_all(&self.db_pool)
        .await
        .map_err(|e| format!("Failed to fetch settlements from database: {}", e))?;

        let mut settlement_map = HashMap::new();
        for settlement in settlements {
            settlement_map.insert(settlement.settlement_id.clone(), settlement);
        }

        Ok(settlement_map)
    }

    async fn compare_settlements(
        &self, 
        csv_settlements: Vec<CsvSettlementRecord>, 
        mut db_settlements: HashMap<String, SettlementRow>
    ) -> Result<ReconciliationReport, String> {
        let mut matched_settlements = 0;
        let mut unmatched_csv_settlements = Vec::new();
        let mut discrepancies = Vec::new();
        let mut new_settlements_created = 0;
        let mut updated_settlements = 0;

        for csv_settlement in &csv_settlements {
            if let Some(db_settlement) = db_settlements.remove(&csv_settlement.settlement_id) {
                // Settlement exists in both CSV and DB - check for discrepancies
                matched_settlements += 1;
                let settlement_discrepancies = self.find_discrepancies(&csv_settlement, &db_settlement);
                discrepancies.extend(settlement_discrepancies);
                
                if !discrepancies.is_empty() {
                    // Update DB settlement if there are discrepancies
                    if let Err(e) = self.update_settlement_from_csv(&csv_settlement).await {
                        eprintln!("Failed to update settlement {}: {}", csv_settlement.settlement_id, e);
                    } else {
                        updated_settlements += 1;
                    }
                }
            } else {
                // Settlement exists in CSV but not in DB - create new settlement
                unmatched_csv_settlements.push(csv_settlement.settlement_id.clone());
                
                if let Err(e) = self.create_settlement_from_csv(&csv_settlement).await {
                    eprintln!("Failed to create settlement {}: {}", csv_settlement.settlement_id, e);
                } else {
                    new_settlements_created += 1;
                    println!("➕ Created new settlement: {}", csv_settlement.settlement_id);
                }
            }
        }

        // Remaining DB settlements are unmatched (exist in DB but not in CSV)
        let unmatched_db_settlements: Vec<String> = db_settlements.keys().cloned().collect();

        Ok(ReconciliationReport {
            total_csv_settlements: csv_settlements.len(),
            total_db_settlements: db_settlements.len() + matched_settlements,
            matched_settlements,
            unmatched_csv_settlements,
            unmatched_db_settlements,
            discrepancies,
            new_settlements_created,
            updated_settlements,
        })
    }

    fn find_discrepancies(&self, csv: &CsvSettlementRecord, db: &SettlementRow) -> Vec<SettlementDiscrepancy> {
        let mut discrepancies = Vec::new();

        // Check amount
        if (csv.amount - db.amount).abs() > 0.01 {
            discrepancies.push(SettlementDiscrepancy {
                settlement_id: csv.settlement_id.clone(),
                field: "amount".to_string(),
                csv_value: csv.amount.to_string(),
                db_value: db.amount.to_string(),
                variance: Some(csv.amount - db.amount),
            });
        }

        // Check fee
        if (csv.fee - db.fee).abs() > 0.01 {
            discrepancies.push(SettlementDiscrepancy {
                settlement_id: csv.settlement_id.clone(),
                field: "fee".to_string(),
                csv_value: csv.fee.to_string(),
                db_value: db.fee.to_string(),
                variance: Some(csv.fee - db.fee),
            });
        }

        // Check currency
        if csv.currency != db.currency {
            discrepancies.push(SettlementDiscrepancy {
                settlement_id: csv.settlement_id.clone(),
                field: "currency".to_string(),
                csv_value: csv.currency.clone(),
                db_value: db.currency.clone(),
                variance: None,
            });
        }

        // Check gateway
        if csv.gateway != db.gateway {
            discrepancies.push(SettlementDiscrepancy {
                settlement_id: csv.settlement_id.clone(),
                field: "gateway".to_string(),
                csv_value: csv.gateway.clone(),
                db_value: db.gateway.clone(),
                variance: None,
            });
        }

        discrepancies
    }

    async fn create_settlement_from_csv(&self, csv: &CsvSettlementRecord) -> Result<(), String> {
        let settlement_date = self.parse_date(&csv.settlement_date)?;
        let transaction_refs: Vec<String> = csv.transaction_refs
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let request = CreateSettlementRequest {
            settlement_id: csv.settlement_id.clone(),
            gateway: csv.gateway.clone(),
            amount: csv.amount,
            currency: csv.currency.clone(),
            fee: csv.fee,
            settlement_date,
            transaction_refs,
        };

        create_settlement(&self.db_pool, request).await?;
        Ok(())
    }

    async fn update_settlement_from_csv(&self, csv: &CsvSettlementRecord) -> Result<(), String> {
        let settlement_date = self.parse_date(&csv.settlement_date)?;
        let net_amount = csv.amount - csv.fee;

        sqlx::query(
            "UPDATE settlements SET amount = $1, fee = $2, net_amount = $3, currency = $4, 
             settlement_date = $5, updated_at = NOW() WHERE settlement_id = $6"
        )
        .bind(csv.amount)
        .bind(csv.fee)
        .bind(net_amount)
        .bind(&csv.currency)
        .bind(settlement_date)
        .bind(&csv.settlement_id)
        .execute(&self.db_pool)
        .await
        .map_err(|e| format!("Failed to update settlement: {}", e))?;

        Ok(())
    }

    fn parse_date(&self, date_str: &str) -> Result<NaiveDateTime, String> {
        // Try multiple date formats
        let formats = [
            "%Y-%m-%d %H:%M:%S",
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S",
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d",
            "%d/%m/%Y",
            "%m/%d/%Y",
        ];

        for format in &formats {
            if let Ok(dt) = NaiveDateTime::parse_from_str(date_str, format) {
                return Ok(dt);
            }
            // Try parsing as date only and add midnight time
            if let Ok(date) = NaiveDate::parse_from_str(date_str, &format[..10]) {
                return Ok(date.and_hms_opt(0, 0, 0).unwrap());
            }
        }

        Err(format!("Unable to parse date: {}", date_str))
    }

    pub async fn generate_sample_csv(&self, file_path: &str) -> Result<(), String> {
        let mut writer = csv::Writer::from_path(file_path)
            .map_err(|e| format!("Failed to create CSV file: {}", e))?;

        // Write headers
        writer.write_record(&[
            "settlement_id",
            "gateway", 
            "amount",
            "currency",
            "fee",
            "settlement_date",
            "transaction_refs",
            "status"
        ]).map_err(|e| format!("Failed to write CSV headers: {}", e))?;

        // Write sample data
        writer.write_record(&[
            "PSTK_SETTLE_002",
            "paystack",
            "250.00",
            "NGN", 
            "25.00",
            "2025-08-03 10:00:00",
            "ref_001,ref_002,ref_003",
            "settled"
        ]).map_err(|e| format!("Failed to write CSV record: {}", e))?;

        writer.flush().map_err(|e| format!("Failed to flush CSV writer: {}", e))?;
        
        println!("📄 Sample CSV file created at: {}", file_path);
        Ok(())
    }
}