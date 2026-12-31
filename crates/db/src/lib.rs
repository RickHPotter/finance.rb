pub mod config;
pub mod migrations;
pub mod pool;
pub mod repos;
pub mod schema;
pub mod types;

pub use config::{AppConfig, AppEnv, ConfigError, SmtpConfig};
pub use migrations::run_migrations;
pub use pool::{DbError, PoolSettings, connect_pool, health_check};
pub use repos::actionable_messages::{
    ActionableMessageOutcome, MessageActionError, perform_message_action,
    perform_message_action_with_initiator,
};
pub use repos::allocation_mutations::{
    AllocationApplyInput, AllocationApplyMode, AllocationMutationApplyOutcome,
    AllocationMutationError, AllocationMutationInput, AllocationMutationPreview,
    AllocationOperationKind, AllocationOwnerRef, AllocationOwnerType, AllocationPlanStatus,
    AllocationReasonGroup, AllocationTargetKind, apply_allocation_mutation,
    preview_allocation_mutation,
};
pub use repos::attachments::{
    AttachmentError, AttachmentRecordType, AttachmentRow, CreateAttachmentInput,
    create_blob_and_attach, delete_owned_attachment, find_owned_attachment,
    find_readable_attachment,
    list_attachments_for_record,
};
pub use repos::audits::{
    AuditError, AuditOperationRecord, AuditVersionRecord, BeginAuditOperationInput,
    RecordAuditVersionInput, begin_audit_operation_tx, find_audit_operation_with_versions,
    list_audit_operations, list_audit_versions_for_item, record_audit_version_tx,
};
pub use repos::balances::{
    BalanceOverview, BalanceTimelineInput, BalanceTimelinePoint, build_balance_timeline,
    compute_balance_overview,
};
pub use repos::budgets::{
    BudgetError, BudgetIndexFilter, BudgetIndexResult, BudgetMatchedTransactionRecord,
    BudgetRecord, BudgetWithAllocations, BulkBudgetAction, CategoryRecord, CreateBudgetInput,
    EntityRecord, UpdateBudgetInput, bulk_mutate_budgets, create_budgets, create_category_for_user,
    create_entity_for_user, delete_budget, fetch_budget_chips_for_ids,
    fetch_budget_matched_transactions, find_budget,
    list_budgets, list_budgets_index, list_categories_for_user, list_entities_for_user,
    update_budget,
};
pub use repos::card_transactions::{
    CardInstallmentIndexFilter, CardInstallmentIndexResult, CardInstallmentIndexRow,
    CardInstallmentMutationInput, CardInstallmentRecord, CardTransactionFilter,
    CardTransactionLinksRecord, CardTransactionRecord, CardTransactionShowExtras, CardTxError,
    CreateCardTransactionInput, InvoiceCashSummaryRecord, LinkedRecordRef, MonthYearCount,
    PayCardInAdvanceInput, PayInAdvanceWindow, TxCategoryChip, TxEntityChip, TxLineItemChip,
    TypedLinkedRecordRef, UpdateCardTransactionInput, create_card_transaction,
    delete_card_transaction, fetch_allocations_for_tx_ids, fetch_card_allocations_for_tx_ids,
    fetch_card_transaction_show_extras, find_card_transaction_with_installments,
    list_card_installment_index, list_card_transactions, pay_card_in_advance,
    toggle_card_installment_paid, update_card_transaction,
};
pub use repos::cards_and_banks::{
    BankRecord, CardOrBankError, CardRecord, CreateBankAccountInput, CreateUserCardInput,
    ReferenceListItemRecord, ReferenceRecord, UpdateBankAccountInput, UpdateUserCardInput, UserBankAccountDetailRecord,
    UserBankAccountRecord, UserCardDetailRecord, UserCardRecord, create_user_bank_account,
    create_user_card, delete_user_bank_account, delete_user_card,
    find_or_create_reference_for_date, find_owned_user_bank_account_detailed,
    find_owned_user_card, find_owned_user_card_detailed, list_banks, list_cards,
    list_references_for_card, list_user_bank_accounts, list_user_bank_accounts_detailed,
    list_user_cards, list_user_cards_detailed, set_user_bank_account_active,
    update_user_bank_account, update_user_card,
};
pub use repos::entities::{
    EntityDetailRecord, EntityError, EntityMergeApplyOutcome, EntityMergePlan, EntityMergeRowPlan,
    UpdateEntityInput, apply_entity_merge, delete_entity, find_entity_detailed,
    list_entities_detailed, preview_entity_merge, update_entity,
};
pub use repos::cash_transactions::{
    CashInstallmentIndexFilter, CashInstallmentIndexResult, CashInstallmentIndexRow,
    CashInstallmentOverrideInput, CashInstallmentRecord, CashTransactionFilter,
    CashTransactionLinksRecord, CashTransactionRecord, CashTxError, CreateCashTransactionInput,
    PiggyBankReturnSummaryRecord, PiggyBankValuationItemRecord, UpdateCashTransactionInput,
    create_cash_transaction, delete_cash_transaction, fetch_cash_transaction_links,
    fetch_piggy_bank_return_summary, find_cash_transaction_with_installments,
    list_cash_installment_index, list_cash_transactions, pay_multiple_cash_installments,
    toggle_cash_installment_paid, transfer_multiple_cash_installments, update_cash_transaction,
};
pub use repos::categories::{
    CategoryDetail, CategoryError, CreateCategoryFullInput, UpdateCategoryInput,
    create_category_detailed, delete_category, find_category_detailed, list_categories_detailed,
    subtree_ids_for, update_category,
};
pub use repos::category_merges::{
    CategoryMergeApplyOutcome, CategoryMergePlan, CategoryMergeRowPlan, apply_category_merge,
    preview_category_merge,
};
pub use repos::contexts::{
    ContextMutationError, archive_context, create_derived_context, delete_derived_context,
    find_owned_context, list_contexts_for_user, resolve_active_context, switch_active_context,
    unarchive_context, validate_context_name,
};
pub use repos::conversations::{
    ConversationFilter, ConversationKind, ConversationMutationError, ConversationSummaryRow,
    MessageRow, find_accessible_conversation, get_conversation_with_messages,
    list_conversation_participant_user_ids, list_conversations_for_user, mark_conversation_read,
    resolve_conversation, send_human_message, update_participant_flags, validate_message_body,
};
pub use repos::exchanges::{
    EntityTransactionRecord, EntityTransactionWithExchanges, ExchangeError, ExchangeItemInput,
    ExchangeRecord, UpsertEntityTransactionInput, delete_entity_transaction,
    list_entity_transactions_for_tx, upsert_entity_transaction,
};
pub use repos::fiscal_drafts::{
    ConvertDraftInput, ConvertedTransactionOutcome, FiscalDraftError, FiscalDraftRow,
    MAX_DRAFT_ITEMS, MAX_DRAFT_PAYLOAD_BYTES, convert_draft_to_card_transaction,
    convert_draft_to_cash_transaction, create_ocr_draft_with_status, create_ready_fiscal_draft,
    delete_fiscal_draft, find_fiscal_draft, list_fiscal_drafts, update_ocr_draft_outcome,
    validate_ready_payload,
};
pub use repos::fiscal_links::{
    FiscalLinkError, FiscalLinkRecord, create_fiscal_document_link, find_duplicate_fiscal_links,
};
pub use repos::friendships::{
    FriendshipMutationError, FriendshipRow, FriendshipState, create_friendship,
    find_friendship_by_public_id, list_friendships_for_user, merge_auto_accept_policy,
    parse_auto_accept_policy, remove_friendship, update_friendship, validate_state_transition,
};
pub use repos::health_check::{
    HealthCheckDashboardRecord, HealthCheckError, HealthCheckFindingRecord,
    HealthCheckRepairOutcome, HealthCheckResultRecord, repair_all_health_checks,
    repair_health_check, run_health_check_diagnostics,
};
pub use repos::identity::{
    ContextRecord, RegisterError, UserPreferenceRecord, UserProfileRecord, UserRecord,
    consume_reset_password_token, create_registered_user, find_active_context_by_id,
    find_main_context_by_user_id, find_preference_by_user_id, find_profile_by_user_id,
    find_user_by_email, find_user_by_id, hash_reset_token, normalize_email, resolve_login_context,
    set_reset_password_token,
};
pub use repos::investments::{
    CreateInvestmentInput, InvestmentError, InvestmentIndexFilter, InvestmentIndexResult,
    InvestmentIndexRow, InvestmentTypeRecord, UpdateInvestmentInput, create_investment,
    delete_investment, find_investment, list_investment_types, list_investments_index,
    update_investment,
};
pub use repos::ledger_shares::{
    LedgerAccess, LedgerShareError, LedgerShareRecord, SharedLedgerBookResult, SharedLedgerFilter,
    SharedLedgerInstallmentRow, SharedLedgerKind, SharedLedgerMonthSummary, create_ledger_share,
    digest_share_token, list_ledger_shares_for_entity, query_shared_ledger_book,
    resolve_external_share_access, resolve_internal_entity_access, resolve_public_alias_access,
    revoke_ledger_share, rotate_ledger_share,
};
pub use repos::line_items::{
    LineItemError, LineItemInput, LineItemRow, ReplaceLineItemsInput, list_line_items_for_tx,
    replace_line_items_for_tx,
};
pub use repos::monthly_analysis::{
    BreakdownBucket, DirectionBreakdown, MonthlyAnalysisReport, compute_monthly_analysis,
};
pub use repos::piggy_bank_reconciliations::{
    ApplyReconciliationInput, PreviewReconciliationInput, ReconciliationApplyResult,
    ReconciliationPlan, apply_piggy_bank_reconciliation, preview_piggy_bank_reconciliation,
};
pub use repos::piggy_banks::{
    CreatePiggyBankInput, PiggyBankDetail, PiggyBankError, UpdatePiggyBankInput, create_piggy_bank,
    delete_piggy_bank, find_piggy_bank, list_piggy_banks, update_piggy_bank,
};
pub use repos::profile::{
    PreferencePatch, ProfilePatch, ProfileValidationError, compute_display_name, is_valid_landing_page,
    is_valid_locale, is_valid_region, is_valid_time_format, is_valid_timezone,
    update_profile_and_preference,
};
pub use repos::push_subscriptions::{
    DueInstallmentItem, DuePaymentsSummary, PushSubscriptionError, PushSubscriptionRow,
    delete_push_subscription, due_payment_items_for_user, list_push_subscriptions,
    upsert_push_subscription,
};
pub use repos::reference_merges::{
    ReferenceMergeError, ReferenceMergeInput, ReferenceMergeMode, ReferenceMergeOutcome,
    UpdateReferenceInput, merge_user_card_references, update_reference_dates,
};
pub use repos::rollback::{
    RollbackExecuteOutcome, RollbackPreview, RollbackPreviewRow, execute_operation_rollback,
    preview_operation_rollback,
};
pub use repos::subscriptions::{
    AttachedTransactionRow, CreateSubscriptionInput, SubscriptionDetail, SubscriptionError,
    SubscriptionFilter, SubscriptionRow, UpdateSubscriptionInput,
    attach_transactions_to_subscription, bulk_update_subscriptions, create_subscription,
    delete_subscription, find_subscription, list_subscriptions, transition_subscription,
    update_subscription,
};
pub use schema::{
    ColumnExpectation, ObservedColumn, REQUIRED_SCHEMA_CONTRACT, SchemaViolation,
    diff_schema_contract, verify_schema_contract,
};
pub use types::{cents_from_pg, cents_to_pg, timestamp_from_pg, timestamp_to_pg};
