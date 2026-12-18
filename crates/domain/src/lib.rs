pub mod audit;
pub mod category;
pub mod error;
pub mod exchange;
pub mod ledger;
pub mod line_item;
pub mod messages;
pub mod money;
pub mod piggy_bank;
pub mod subscription;
pub mod time;

pub use audit::{
    AUDIT_METADATA_MAX_BYTES, AUDIT_OBJECT_MAX_BYTES, AuditEventKind, AuditResult, AuditSource,
    MutationSource, RollbackAction, RollbackExecuteStatus, RollbackPreviewState,
    compute_object_changes, validate_audit_metadata_size, validate_audit_snapshot_size,
};
pub use category::{
    CategoryMergeApplyStatus, CategoryMergeOutcome, CategoryMergeRowAction, ColourContrastError,
    ContrastAssessment, MINIMUM_CONTRAST_RATIO, SUBSCRIPTION_FAMILY_PARENT_NAMES, TextColourMode,
    assess_contrast, automatic_foreground, contrast_ratio, is_subscription_family_parent_name,
    normalize_hex_colour, relative_luminance,
};
pub use exchange::{
    EntityTxStatus, ExchangeBoundType, ExchangeType, compute_loan_return_percentage,
    format_card_bound_projection_description,
};
pub use line_item::{
    FriendNotificationIntent, LineItemKind, LineItemPlanRule, LineItemRuleError,
    allocate_installment_proportionally, validate_line_item_set,
};
pub use messages::{
    MessageActionKind, MessageActionState, MessageKind, ParsedNotificationHeader,
    parse_actionable_headers, validate_action_transition,
};
pub use piggy_bank::{
    IofStatus, PIGGY_BANK_IOF_EXEMPT_DAYS, ReconciliationApplyStatus, ReconciliationPlanStatus,
    days_until_iof_exempt, default_iof_exempt_on, evaluate_iof_status,
};
pub use subscription::{
    SubscriptionBulkAction, SubscriptionKind, SubscriptionLifecycleEvent, SubscriptionStatus,
    expected_kind_for_main_category_family, transition_subscription_status,
};

pub use error::{DomainError, ErrorCode};
pub use ledger::{
    BillingReferenceDates, CardKind, InstallmentPlanItem, InstallmentSnapshot, ReferenceMergeMode,
    add_months_clamped, calculate_reference_dates, can_destroy_with_history,
    can_edit_unpaid_future_installments, days_in_month, has_paid_history, is_partially_paid,
    latest_paid_installment_date, split_installments,
};
pub use money::Cents;
pub use time::{
    APP_TIMEZONE, brasilia_naive_to_utc_naive, now_brasilia, to_brasilia, utc_from_naive,
};
