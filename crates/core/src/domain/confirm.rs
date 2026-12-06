//! Class gate for Access operations (ADR-0009, docs/11 section 5).
//! Production wins over count. More than 3 nodes needs a button confirmation.
use super::context::Context;
use crate::error::AppError;
use serde::Serialize;

/// Nodes above this count need a confirmation even outside production.
pub const CONFIRM_ABOVE_NODES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ConfirmationRequirement {
    /// Run without asking.
    None,
    /// Button-only confirmation naming the count.
    Button { count: usize },
    /// Production: the user types the last 4 digits of the account ID.
    TypeLast4 { last4: String },
    /// Read-only context: the operation is refused.
    Refused,
}

impl ConfirmationRequirement {
    /// Decide the gate for an Access operation on `count` targets.
    pub fn for_access(ctx: &Context, count: usize) -> Self {
        if ctx.read_only {
            Self::Refused
        } else if ctx.production {
            Self::TypeLast4 {
                last4: last4(&ctx.account_id),
            }
        } else if count > CONFIRM_ABOVE_NODES {
            Self::Button { count }
        } else {
            Self::None
        }
    }

    pub fn needs_confirmation(&self) -> bool {
        matches!(self, Self::Button { .. } | Self::TypeLast4 { .. })
    }

    /// `Err(ReadOnlyContext)` for `Refused`, `Ok` otherwise.
    pub fn ensure_allowed(&self) -> Result<(), AppError> {
        match self {
            Self::Refused => Err(AppError::read_only_context()),
            _ => Ok(()),
        }
    }

    /// Check what the user supplied. Buttons need no text. Production needs the exact last 4.
    pub fn check(&self, typed: Option<&str>) -> Result<(), AppError> {
        match self {
            Self::None | Self::Button { .. } => Ok(()),
            Self::TypeLast4 { last4 } => match typed {
                Some(t) if t.trim() == last4 => Ok(()),
                _ => Err(AppError::confirmation_invalid()),
            },
            Self::Refused => Err(AppError::read_only_context()),
        }
    }
}

fn last4(account_id: &str) -> String {
    let n = account_id.chars().count();
    account_id.chars().skip(n.saturating_sub(4)).collect()
}

/// What the backend shows in the dialog. Built from the stored `Context`, never from UI input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfirmationPrompt {
    pub account_id: String,
    pub region: String,
    pub principal_arn: String,
    /// Targets by name or ID, plus ports for tunnels.
    pub targets: Vec<String>,
    /// What will happen, for example "shell session" or "tunnel to db.internal:5432".
    pub operation: String,
    /// Ports involved (local and remote) for tunnels. Empty for shell sessions.
    pub ports: Vec<u16>,
    /// The production pattern that matched the context, if any.
    pub matched_pattern: Option<String>,
    pub requirement: ConfirmationRequirement,
}

impl ConfirmationPrompt {
    pub fn new(
        ctx: &Context,
        targets: Vec<String>,
        operation: &str,
        ports: Vec<u16>,
        requirement: ConfirmationRequirement,
    ) -> Self {
        Self {
            account_id: ctx.account_id.clone(),
            region: ctx.region.as_str().to_owned(),
            principal_arn: ctx.principal_arn.clone(),
            targets,
            operation: operation.to_owned(),
            ports,
            matched_pattern: ctx.matched_pattern.clone(),
            requirement,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::session::tests::ctx;

    #[test]
    fn plain_context_up_to_three_nodes_needs_nothing() {
        for n in 1..=3 {
            assert_eq!(
                ConfirmationRequirement::for_access(&ctx(), n),
                ConfirmationRequirement::None
            );
        }
    }

    #[test]
    fn four_nodes_need_button() {
        let r = ConfirmationRequirement::for_access(&ctx(), 4);
        assert_eq!(r, ConfirmationRequirement::Button { count: 4 });
        assert!(r.needs_confirmation());
        assert!(r.check(None).is_ok());
    }

    #[test]
    fn production_needs_last4_right_and_wrong() {
        let mut c = ctx();
        c.production = true;
        let r = ConfirmationRequirement::for_access(&c, 1);
        assert_eq!(
            r,
            ConfirmationRequirement::TypeLast4 {
                last4: "9012".to_owned()
            }
        );
        assert!(r.check(Some("9012")).is_ok());
        assert!(r.check(Some(" 9012 ")).is_ok());
        assert!(r.check(Some("0000")).is_err());
        assert!(r.check(Some("")).is_err());
        assert!(r.check(None).is_err());
    }

    #[test]
    fn production_wins_over_count() {
        let mut c = ctx();
        c.production = true;
        assert!(matches!(
            ConfirmationRequirement::for_access(&c, 10),
            ConfirmationRequirement::TypeLast4 { .. }
        ));
    }

    #[test]
    fn read_only_is_refused_even_in_production() {
        let mut c = ctx();
        c.read_only = true;
        c.production = true;
        let r = ConfirmationRequirement::for_access(&c, 1);
        assert_eq!(r, ConfirmationRequirement::Refused);
        assert!(r.ensure_allowed().is_err());
        assert!(r.check(Some("9012")).is_err());
    }

    #[test]
    fn prompt_names_account_region_targets() {
        let r = ConfirmationRequirement::Button { count: 4 };
        let mut c = ctx();
        c.matched_pattern = Some("prod-*".to_owned());
        let p = ConfirmationPrompt::new(
            &c,
            vec!["a".into(), "b".into()],
            "tunnel to db:5432",
            vec![5432, 15432],
            r,
        );
        assert_eq!(p.account_id, "123456789012");
        assert_eq!(p.region, "us-east-1");
        assert_eq!(p.targets.len(), 2);
        assert_eq!(p.operation, "tunnel to db:5432");
        assert_eq!(p.ports, vec![5432, 15432]);
        assert_eq!(p.matched_pattern.as_deref(), Some("prod-*"));
    }

    #[test]
    fn production_with_one_node_needs_last4_not_none() {
        let mut c = ctx();
        c.production = true;
        let r = ConfirmationRequirement::for_access(&c, 1);
        assert!(r.needs_confirmation());
        assert!(r.check(Some("9013")).is_err());
        assert!(r.check(Some("12345")).is_err());
        assert!(r.check(Some("9012")).is_ok());
    }

    #[test]
    fn read_only_wins_and_has_no_prompt_path() {
        let mut c = ctx();
        c.read_only = true;
        for n in [1, 4, 10] {
            assert_eq!(
                ConfirmationRequirement::for_access(&c, n),
                ConfirmationRequirement::Refused
            );
        }
    }
}
