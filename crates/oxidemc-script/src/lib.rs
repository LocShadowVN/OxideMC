pub mod engine;
pub mod model;
pub mod templates;

pub use engine::{ScriptExecutionResult, run_hook, run_script};
pub use model::{
    AutomationScript, ScriptHook, ScriptStore, VisualAction, compile_visual_actions_to_rhai,
};
pub use templates::builtin_templates;
