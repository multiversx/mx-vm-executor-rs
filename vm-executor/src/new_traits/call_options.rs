/// Everything that varies from one call to the next on the same instance.
///
/// The counterpart of [`crate::InstanceConfig`], which fixes what an instance is for its whole
/// life. What goes here is decided by the host per execution and must be set afresh every
/// time: an instance is reused across executions (warm, or after [`crate::Instance::reset`]),
/// so a value left over from an earlier call would silently govern the next one. Taking it as
/// an argument of [`crate::Instance::call`] makes that impossible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallOptions {
    /// The gas available to the call, in metering points.
    ///
    /// The call stops with [`crate::BreakpointValue::OutOfGas`] when the instance's points
    /// used exceed it. Points used are not reset by the call: they belong to the instance, see
    /// [`crate::Instance::set_points_used`].
    pub points_limit: u64,
}

impl CallOptions {
    /// Options for a call that stops once the instance's points used exceed `points_limit`.
    pub fn new(points_limit: u64) -> Self {
        CallOptions { points_limit }
    }
}
