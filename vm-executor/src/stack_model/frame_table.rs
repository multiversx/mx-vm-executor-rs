#[cfg(test)]
use super::FunctionLimits;
use super::StackModel;

/// The frame weights of a module, one per defined function, in code section order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTable {
    pub weights: Vec<u64>,
}

impl FrameTable {
    /// The weight of the heaviest function: the stack that the running (innermost) function can
    /// use without having made any call yet, which the counters do not include.
    pub fn allowance(&self) -> u64 {
        self.weights.iter().copied().max().unwrap_or(0)
    }
}

/// What the stack limit needs to know about a module: the model of the version in use, and the
/// weights that it gives to the functions of the module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleStackModel {
    pub model: StackModel,
    pub frame_table: FrameTable,
}

impl ModuleStackModel {
    /// The frame weight over which a call traps: the budget minus the allowance, so that the
    /// counted frames plus any one running frame stay inside the budget. The prepass refuses a
    /// function heavier than `max_frame_weight`, which is at most `max_weight`, so this does not
    /// saturate for a module that passed it.
    pub fn weight_limit(&self) -> u64 {
        self.model
            .max_weight
            .saturating_sub(self.frame_table.allowance())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(max_weight: u64, weights: Vec<u64>) -> ModuleStackModel {
        ModuleStackModel {
            model: StackModel {
                max_weight,
                limits: FunctionLimits::NONE,
                frame_base: 0,
                frame_per_param: 0,
                frame_per_local: 0,
                frame_per_value: 0,
            },
            frame_table: FrameTable { weights },
        }
    }

    #[test]
    fn the_allowance_is_the_heaviest_function() {
        assert_eq!(
            FrameTable {
                weights: vec![5, 90, 7]
            }
            .allowance(),
            90
        );
        assert_eq!(FrameTable { weights: vec![] }.allowance(), 0);
    }

    #[test]
    fn the_weight_limit_is_the_budget_minus_the_allowance() {
        assert_eq!(module(1000, vec![5, 90, 7]).weight_limit(), 910);
        assert_eq!(module(50, vec![90]).weight_limit(), 0);
    }
}
