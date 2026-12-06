use super::lock;
use crate::domain::preflight::Tool;
use crate::error::AppError;
use crate::ports::ToolProbe;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Scripted `--version` output per tool, with a spawn counter. An unscripted tool is missing.
#[derive(Default)]
pub struct FakeToolProbe {
    outputs: Mutex<BTreeMap<u8, String>>,
    calls: Mutex<BTreeMap<u8, usize>>,
}

fn key(tool: Tool) -> u8 {
    match tool {
        Tool::AwsCli => 0,
        Tool::Plugin => 1,
    }
}

impl FakeToolProbe {
    pub fn new() -> Self {
        Self::default()
    }
    /// Both tools present at versions that satisfy the minimums.
    pub fn all_ok() -> Self {
        let p = Self::new();
        p.set(
            Tool::AwsCli,
            "aws-cli/2.15.0 Python/3.11.6 Linux/6.1 exe/x86_64",
        );
        p.set(Tool::Plugin, "1.2.764.0");
        p
    }
    pub fn set(&self, tool: Tool, output: &str) {
        lock(&self.outputs).insert(key(tool), output.to_owned());
    }
    /// Make the tool missing.
    pub fn remove(&self, tool: Tool) {
        lock(&self.outputs).remove(&key(tool));
    }
    /// How many times `--version` was run for the tool.
    pub fn spawn_count(&self, tool: Tool) -> usize {
        lock(&self.calls).get(&key(tool)).copied().unwrap_or(0)
    }
    pub fn total_spawns(&self) -> usize {
        lock(&self.calls).values().sum()
    }
}

impl ToolProbe for FakeToolProbe {
    fn run_version(&self, tool: Tool) -> Result<String, AppError> {
        *lock(&self.calls).entry(key(tool)).or_insert(0) += 1;
        lock(&self.outputs)
            .get(&key(tool))
            .cloned()
            .ok_or_else(|| AppError::launch_failed("tool not found"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_output_and_counter() {
        let p = FakeToolProbe::all_ok();
        assert!(p.run_version(Tool::Plugin).is_ok());
        assert!(p.run_version(Tool::Plugin).is_ok());
        assert_eq!(p.spawn_count(Tool::Plugin), 2);
        assert_eq!(p.spawn_count(Tool::AwsCli), 0);
        p.remove(Tool::AwsCli);
        assert!(p.run_version(Tool::AwsCli).is_err());
        assert_eq!(p.total_spawns(), 3);
    }
}
