//! Tri-state readiness (docs/05 principle 6).
use serde::Serialize;

/// SSM `PingStatus` as reported by `DescribeInstanceInformation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum PingStatus {
    #[default]
    Online,
    ConnectionLost,
    Inactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NotReadyCause {
    ConnectionLost,
    Inactive,
    NotManaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Readiness {
    Ready,
    NotReady(NotReadyCause),
    Unknown,
}

impl Readiness {
    pub fn from_ping(ping: PingStatus) -> Self {
        match ping {
            PingStatus::Online => Self::Ready,
            PingStatus::ConnectionLost => Self::NotReady(NotReadyCause::ConnectionLost),
            PingStatus::Inactive => Self::NotReady(NotReadyCause::Inactive),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_maps_to_readiness() {
        assert_eq!(Readiness::from_ping(PingStatus::Online), Readiness::Ready);
        assert_eq!(
            Readiness::from_ping(PingStatus::ConnectionLost),
            Readiness::NotReady(NotReadyCause::ConnectionLost)
        );
        assert_eq!(
            Readiness::from_ping(PingStatus::Inactive),
            Readiness::NotReady(NotReadyCause::Inactive)
        );
    }
}
