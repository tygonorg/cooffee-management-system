use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{
        CreateExpenseCategoryRequest, CreateExpenseRequest, ExpenseCategory, ExpenseListResponse,
        ExpenseRow, FinancialTransactionListResponse, FinancialTransactionRow, FundAccount,
        ListExpensesQuery, ListFinancialTransactionsQuery, ManualTransactionRequest, NewAuditLog,
        PnlStatementResponse, ReportRangeQuery, TransferFundRequest, TransferFundResponse,
        UpdateExpenseRequest, UserRole,
    },
    routes::AppState,
};

pub async fn list_fund_accounts(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<FundAccount>>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let items = state.db.list_fund_accounts().await?;
    Ok(Json(items))
}

pub async fn transfer_funds(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<TransferFundRequest>,
) -> AppResult<(StatusCode, Json<TransferFundResponse>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .transfer_funds(payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "finance.fund_transfer".to_string(),
            entity_type: "fund_account".to_string(),
            entity_id: Some(res.from_account.id.clone()),
            details: json!({
                "from_code": res.from_account.code,
                "to_code": res.to_account.code,
                "amount": res.transfer_out.amount,
                "note": res.transfer_out.note,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(res)))
}

pub async fn create_manual_transaction(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<ManualTransactionRequest>,
) -> AppResult<(StatusCode, Json<FinancialTransactionRow>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let tx = state
        .db
        .create_manual_transaction(payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "finance.manual_transaction".to_string(),
            entity_type: "financial_transaction".to_string(),
            entity_id: Some(tx.id.clone()),
            details: json!({
                "fund_account_code": tx.fund_account_code,
                "tx_type": tx.tx_type,
                "category": tx.category,
                "amount": tx.amount,
                "note": tx.note,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(tx)))
}

pub async fn list_transactions(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListFinancialTransactionsQuery>,
) -> AppResult<Json<FinancialTransactionListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state.db.list_financial_transactions(&query).await?;
    Ok(Json(res))
}

pub async fn list_expense_categories(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<ExpenseCategory>>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let items = state.db.list_expense_categories().await?;
    Ok(Json(items))
}

pub async fn create_expense_category(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateExpenseCategoryRequest>,
) -> AppResult<(StatusCode, Json<ExpenseCategory>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let cat = state.db.create_expense_category(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "expense_category.create".to_string(),
            entity_type: "expense_category".to_string(),
            entity_id: Some(cat.id.clone()),
            details: json!({
                "code": cat.code,
                "name": cat.name,
                "cost_type": cat.cost_type,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(cat)))
}

pub async fn list_expenses(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListExpensesQuery>,
) -> AppResult<Json<ExpenseListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state.db.list_expenses(&query).await?;
    Ok(Json(res))
}

pub async fn create_expense(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateExpenseRequest>,
) -> AppResult<(StatusCode, Json<ExpenseRow>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let row = state
        .db
        .create_expense(payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "expense.create".to_string(),
            entity_type: "expense".to_string(),
            entity_id: Some(row.id.clone()),
            details: json!({
                "expense_code": row.expense_code,
                "title": row.title,
                "amount": row.amount,
                "cost_type": row.cost_type,
                "amortize_months": row.amortize_months,
                "fund_account_id": row.fund_account_id,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn update_expense(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateExpenseRequest>,
) -> AppResult<Json<ExpenseRow>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let row = state
        .db
        .update_expense(&id, payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "expense.update".to_string(),
            entity_type: "expense".to_string(),
            entity_id: Some(row.id.clone()),
            details: json!({
                "expense_code": row.expense_code,
                "title": row.title,
                "amount": row.amount,
                "cost_type": row.cost_type,
                "amortize_months": row.amortize_months,
            }),
        })
        .await?;
    Ok(Json(row))
}

pub async fn delete_expense(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ExpenseRow>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let deleted = state
        .db
        .delete_expense(&id, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "expense.delete".to_string(),
            entity_type: "expense".to_string(),
            entity_id: Some(deleted.id.clone()),
            details: json!({
                "expense_code": deleted.expense_code,
                "title": deleted.title,
                "amount": deleted.amount,
                "refunded_fund_account_id": deleted.fund_account_id,
            }),
        })
        .await?;
    Ok(Json(deleted))
}

pub async fn get_pnl(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ReportRangeQuery>,
) -> AppResult<Json<PnlStatementResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let pnl = state
        .db
        .get_pnl_statement(
            query.from.as_deref(),
            query.to.as_deref(),
            &state.config.store_timezone,
        )
        .await?;
    Ok(Json(pnl))
}
