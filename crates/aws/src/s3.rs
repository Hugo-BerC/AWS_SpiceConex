//! S3 reads (read client). `ListBuckets`, `GetBucketLocation` and the bucket configuration reads,
//! made with a client of the bucket's region. No object is listed or read.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_s3 as s3;
use aws_smithy_types::error::metadata::ProvideErrorMetadata;
use aws_types::region::Region;
use core::domain::s3::{location_region, validate_bucket_name, Bucket, BucketDetail};
use core::error::{AppError, ErrorKind};
use core::ports::Scope;

/// IAM actions of the S3 page, for documentation. Not compared with `policies/` (owner
/// direction: no policy work in this change).
pub const S3_ACTIONS: &[&str] = &[
    "s3:ListAllMyBuckets",
    "s3:GetBucketLocation",
    "s3:GetBucketVersioning",
    "s3:GetEncryptionConfiguration",
    "s3:GetBucketPublicAccessBlock",
    "s3:GetBucketPolicyStatus",
    "s3:GetBucketObjectLockConfiguration",
    "s3:GetLifecycleConfiguration",
    "s3:GetReplicationConfiguration",
    "s3:GetBucketLogging",
    "s3:GetBucketTagging",
];

const MAX_BUCKETS: usize = 10_000;

/// Error codes S3 uses for "this part is not configured".
const NOT_CONFIGURED: &[&str] = &[
    "ServerSideEncryptionConfigurationNotFoundError",
    "NoSuchPublicAccessBlockConfiguration",
    "ObjectLockConfigurationNotFoundError",
    "NoSuchLifecycleConfiguration",
    "ReplicationConfigurationNotFoundError",
    "NoSuchTagSet",
    "NoSuchBucketPolicy",
];

/// `Ok(None)` when the part is not configured; `Err(note)` when the read failed.
fn part<T, E, R>(
    name: &str,
    action: &str,
    r: Result<T, aws_smithy_runtime_api::client::result::SdkError<E, R>>,
) -> Result<Option<T>, String>
where
    E: std::error::Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: std::fmt::Debug,
{
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if ProvideErrorMetadata::code(&e).is_some_and(|c| NOT_CONFIGURED.contains(&c)) => {
            Ok(None)
        }
        Err(e) => {
            let mapped = map_sdk_error(action, &e);
            Err(if mapped.kind == ErrorKind::AccessDenied {
                format!("{name}: access denied")
            } else {
                format!("{name}: {}", mapped.user_message)
            })
        }
    }
}

impl SdkAws {
    fn s3_in(&self, scope: &Scope<'_>, region: &str) -> s3::Client {
        let config = self
            .sdk_config(scope)
            .into_builder()
            .region(Region::new(region.to_owned()))
            .build();
        s3::Client::new(&config)
    }

    pub(crate) async fn do_list_s3_buckets(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<Bucket>, AppError> {
        let client = s3::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_buckets()
                .max_buckets(1000)
                .set_continuation_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("s3:ListAllMyBuckets", &e))?;
            out.extend(page.buckets().iter().filter_map(|b| {
                Some(Bucket {
                    name: b.name()?.to_owned(),
                    region: b.bucket_region().map(str::to_owned),
                    created: b.creation_date().map(ToString::to_string),
                })
            }));
            token = page.continuation_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_BUCKETS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_s3_bucket_region(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> Result<String, AppError> {
        validate_bucket_name(name)?;
        let out = s3::Client::new(&self.sdk_config(scope))
            .get_bucket_location()
            .bucket(name)
            .send()
            .await
            .map_err(|e| map_sdk_error("s3:GetBucketLocation", &e))?;
        Ok(location_region(
            out.location_constraint().map(|c| c.as_str()),
        ))
    }

    pub(crate) async fn do_s3_bucket_detail(
        &self,
        scope: &Scope<'_>,
        region: &str,
        name: &str,
    ) -> Result<BucketDetail, AppError> {
        validate_bucket_name(name)?;
        let c = self.s3_in(scope, region);
        let mut d = BucketDetail {
            name: name.to_owned(),
            region: region.to_owned(),
            ..BucketDetail::default()
        };
        let mut notes = Vec::new();
        let mut keep = |r: Result<(), String>| {
            if let Err(n) = r {
                notes.push(n);
            }
        };
        keep(
            part(
                "Versioning",
                "s3:GetBucketVersioning",
                c.get_bucket_versioning().bucket(name).send().await,
            )
            .map(|o| {
                if let Some(v) = o {
                    d.versioning = Some(
                        v.status()
                            .map_or("Never enabled", |s| s.as_str())
                            .to_owned(),
                    );
                    d.mfa_delete = v.mfa_delete().map(|m| m.as_str().to_owned());
                }
            }),
        );
        keep(
            part(
                "Encryption",
                "s3:GetEncryptionConfiguration",
                c.get_bucket_encryption().bucket(name).send().await,
            )
            .map(|o| {
                d.encryption = o.and_then(|e| {
                    let rule = e.server_side_encryption_configuration()?.rules().first()?;
                    let def = rule.apply_server_side_encryption_by_default()?;
                    let mut s = def.sse_algorithm().as_str().to_owned();
                    if let Some(k) = def.kms_master_key_id() {
                        s.push_str(&format!(" ({k})"));
                    }
                    if rule.bucket_key_enabled() == Some(true) {
                        s.push_str(", bucket key on");
                    }
                    Some(s)
                });
            }),
        );
        keep(
            part(
                "Block Public Access",
                "s3:GetBucketPublicAccessBlock",
                c.get_public_access_block().bucket(name).send().await,
            )
            .map(|o| {
                if let Some(cfg) = o.and_then(|p| p.public_access_block_configuration().cloned()) {
                    let f = |n: &str, v: Option<bool>| {
                        format!("{n}: {}", if v == Some(true) { "on" } else { "off" })
                    };
                    d.public_access_block = vec![
                        f("BlockPublicAcls", cfg.block_public_acls()),
                        f("IgnorePublicAcls", cfg.ignore_public_acls()),
                        f("BlockPublicPolicy", cfg.block_public_policy()),
                        f("RestrictPublicBuckets", cfg.restrict_public_buckets()),
                    ];
                }
            }),
        );
        keep(
            part(
                "Policy status",
                "s3:GetBucketPolicyStatus",
                c.get_bucket_policy_status().bucket(name).send().await,
            )
            .map(|o| {
                d.policy_public = Some(
                    o.and_then(|p| p.policy_status().and_then(|s| s.is_public()))
                        .unwrap_or(false),
                );
            }),
        );
        keep(
            part(
                "Object Lock",
                "s3:GetBucketObjectLockConfiguration",
                c.get_object_lock_configuration().bucket(name).send().await,
            )
            .map(|o| {
                d.object_lock = o
                    .and_then(|l| l.object_lock_configuration().cloned())
                    .map(|l| {
                        let on = l
                            .object_lock_enabled()
                            .map_or("Disabled", |e| e.as_str())
                            .to_owned();
                        match l.rule().and_then(|r| r.default_retention()) {
                            Some(r) => format!(
                                "{on}, default {} {}",
                                r.mode().map_or("", |m| m.as_str()),
                                r.days()
                                    .map(|n| format!("{n} days"))
                                    .or_else(|| r.years().map(|n| format!("{n} years")))
                                    .unwrap_or_default()
                            ),
                            None => on,
                        }
                    });
            }),
        );
        keep(
            part(
                "Lifecycle",
                "s3:GetLifecycleConfiguration",
                c.get_bucket_lifecycle_configuration()
                    .bucket(name)
                    .send()
                    .await,
            )
            .map(|o| d.lifecycle_rules = o.map(|l| l.rules().len())),
        );
        keep(
            part(
                "Replication",
                "s3:GetReplicationConfiguration",
                c.get_bucket_replication().bucket(name).send().await,
            )
            .map(|o| {
                d.replication = o
                    .and_then(|r| r.replication_configuration().cloned())
                    .map(|r| format!("{} rules", r.rules().len()));
            }),
        );
        keep(
            part(
                "Logging",
                "s3:GetBucketLogging",
                c.get_bucket_logging().bucket(name).send().await,
            )
            .map(|o| {
                d.logging = o
                    .and_then(|l| l.logging_enabled().cloned())
                    .map(|l| format!("to {}/{}", l.target_bucket(), l.target_prefix()));
            }),
        );
        keep(
            part(
                "Tags",
                "s3:GetBucketTagging",
                c.get_bucket_tagging().bucket(name).send().await,
            )
            .map(|o| {
                d.tags = o
                    .map(|t| {
                        t.tag_set()
                            .iter()
                            .map(|t| format!("{}={}", t.key(), t.value()))
                            .collect()
                    })
                    .unwrap_or_default();
            }),
        );
        d.notes = notes;
        Ok(d)
    }
}
