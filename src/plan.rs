/// The prompt `dev new` hands to Claude to plan a feature: the exploration
/// instructions, with the user's description dropped in at `{{prompt}}`.
const TEMPLATE: &str = include_str!("plan_template.md");

const PLACEHOLDER: &str = "{{prompt}}";

/// Fill the template with the feature `description`. Only the template's own
/// placeholder is replaced, so a `{{prompt}}` inside the description is kept
/// as written.
pub fn build_prompt(description: &str) -> String {
    TEMPLATE.replacen(PLACEHOLDER, description.trim(), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_description_is_dropped_into_the_template() {
        let prompt = build_prompt("  Add CSV export\n\nWith a header row.\n");
        assert!(prompt.contains("# The feature\n\nAdd CSV export\n\nWith a header row.\n\n# How"));
        assert!(!prompt.contains(PLACEHOLDER));
    }

    #[test]
    fn a_placeholder_typed_in_the_description_is_left_alone() {
        let prompt = build_prompt("use {{prompt}} syntax");
        assert!(prompt.contains("use {{prompt}} syntax"));
    }

    #[test]
    fn the_template_asks_for_the_tickets_file_format_dev_tickets_reads() {
        assert!(TEMPLATE.contains("### Task 1:"));
        assert!(TEMPLATE.contains("temp/Follow Ups.md"));
        assert!(TEMPLATE.contains("temp/Plan.md"));
    }
}
