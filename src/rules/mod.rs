//! The registry of formatting rules.

use crate::engine::RuleEntry;

mod annotation;
mod annotation_spacing;
mod argument_list_wrapping;
mod binary_expression_wrapping;
mod blank_line_before_declaration;
mod blank_line_between_when_conditions;
mod block_comment_initial_star_alignment;
mod braces;
mod chain_method_continuation;
mod chain_wrapping;
mod class_signature;
mod colon_spacing;
mod comma_spacing;
mod comment_spacing;
mod comment_wrapping;
mod context_receiver_list_wrapping;
mod context_receiver_wrapping;
mod context_wrapping;
mod curly_spacing;
mod dot_spacing;
mod double_colon_spacing;
mod enum_wrapping;
mod expression_operand_wrapping;
mod final_newline;
mod fun_keyword_spacing;
mod function_expression_body;
mod function_literal;
mod function_return_type_spacing;
mod function_signature;
mod function_start_of_body_spacing;
mod function_type_modifier_spacing;
mod function_type_reference_spacing;
mod if_else_bracing;
mod if_else_wrapping;
mod import_layout;
mod import_ordering;
mod indent;
mod kdoc_wrapping;
mod keyword_spacing;
mod ktlint_suppression;
mod line_wrapping;
mod modifier_list_spacing;
mod modifier_order;
mod multiline_expression_wrapping;
mod multiline_if_else;
mod multiline_loop;
mod no_blank_line_before_rbrace;
mod no_blank_line_in_list;
mod no_blank_lines_in_chained_method_calls;
mod no_consecutive_blank_lines;
mod no_empty_class_body;
mod no_empty_first_line_in_class_body;
mod no_empty_first_line_in_method_block;
mod no_line_break_after_else;
mod no_line_break_before_assignment;
mod no_multi_spaces;
mod no_semi;
mod no_single_line_block_comment;
mod no_trailing_spaces;
mod no_unit_return;
mod no_unused_imports;
mod nullable_type_spacing;
mod op_spacing;
mod parameter_list_spacing;
mod parameter_list_wrapping;
mod parameter_wrapping;
mod paren_spacing;
mod property_wrapping;
mod range_spacing;
mod spacing_around_angle_brackets;
mod spacing_between_declarations_with_annotations;
mod spacing_between_declarations_with_comments;
mod spacing_between_function_name_and_opening_parenthesis;
mod square_brackets_spacing;
mod statement_wrapping;
mod string_template;
mod string_template_indent;
mod then_spacing;
mod trailing_comma_on_call_site;
mod trailing_comma_on_declaration_site;
mod try_catch_finally_spacing;
mod type_argument_list_spacing;
mod type_parameter_list_spacing;
mod unary_op_spacing;
mod unnecessary_parentheses_before_trailing_lambda;
mod when_entry_bracing;
mod wrapping;

/// Every implemented rule, in no particular order.
pub fn registry() -> &'static [RuleEntry] {
    &[
        annotation::ENTRY,
        annotation_spacing::ENTRY,
        argument_list_wrapping::ENTRY,
        binary_expression_wrapping::ENTRY,
        blank_line_before_declaration::ENTRY,
        blank_line_between_when_conditions::ENTRY,
        block_comment_initial_star_alignment::ENTRY,
        chain_method_continuation::ENTRY,
        chain_wrapping::ENTRY,
        class_signature::ENTRY,
        colon_spacing::ENTRY,
        comma_spacing::ENTRY,
        comment_spacing::ENTRY,
        comment_wrapping::ENTRY,
        context_receiver_list_wrapping::ENTRY,
        context_receiver_wrapping::ENTRY,
        curly_spacing::ENTRY,
        dot_spacing::ENTRY,
        double_colon_spacing::ENTRY,
        enum_wrapping::ENTRY,
        expression_operand_wrapping::ENTRY,
        final_newline::ENTRY,
        fun_keyword_spacing::ENTRY,
        function_expression_body::ENTRY,
        function_literal::ENTRY,
        function_return_type_spacing::ENTRY,
        function_signature::ENTRY,
        function_start_of_body_spacing::ENTRY,
        function_type_modifier_spacing::ENTRY,
        function_type_reference_spacing::ENTRY,
        if_else_bracing::ENTRY,
        if_else_wrapping::ENTRY,
        import_ordering::ENTRY,
        indent::ENTRY,
        kdoc_wrapping::ENTRY,
        keyword_spacing::ENTRY,
        ktlint_suppression::ENTRY,
        modifier_list_spacing::ENTRY,
        modifier_order::ENTRY,
        multiline_expression_wrapping::ENTRY,
        multiline_if_else::ENTRY,
        multiline_loop::ENTRY,
        no_blank_line_before_rbrace::ENTRY,
        no_blank_line_in_list::ENTRY,
        no_blank_lines_in_chained_method_calls::ENTRY,
        no_consecutive_blank_lines::ENTRY,
        no_empty_class_body::ENTRY,
        no_empty_first_line_in_class_body::ENTRY,
        no_empty_first_line_in_method_block::ENTRY,
        no_line_break_after_else::ENTRY,
        no_line_break_before_assignment::ENTRY,
        no_multi_spaces::ENTRY,
        no_semi::ENTRY,
        no_single_line_block_comment::ENTRY,
        no_trailing_spaces::ENTRY,
        no_unit_return::ENTRY,
        no_unused_imports::ENTRY,
        nullable_type_spacing::ENTRY,
        op_spacing::ENTRY,
        parameter_list_spacing::ENTRY,
        parameter_list_wrapping::ENTRY,
        parameter_wrapping::ENTRY,
        paren_spacing::ENTRY,
        property_wrapping::ENTRY,
        range_spacing::ENTRY,
        spacing_around_angle_brackets::ENTRY,
        spacing_between_declarations_with_annotations::ENTRY,
        spacing_between_declarations_with_comments::ENTRY,
        spacing_between_function_name_and_opening_parenthesis::ENTRY,
        square_brackets_spacing::ENTRY,
        statement_wrapping::ENTRY,
        string_template::ENTRY,
        string_template_indent::ENTRY,
        then_spacing::ENTRY,
        trailing_comma_on_call_site::ENTRY,
        trailing_comma_on_declaration_site::ENTRY,
        try_catch_finally_spacing::ENTRY,
        type_argument_list_spacing::ENTRY,
        type_parameter_list_spacing::ENTRY,
        unary_op_spacing::ENTRY,
        unnecessary_parentheses_before_trailing_lambda::ENTRY,
        when_entry_bracing::ENTRY,
        wrapping::ENTRY,
    ]
}

/// Formats `source` with one rule, allowing changes to line `changed` only.
#[cfg(test)]
pub(crate) fn format_line(entry: RuleEntry, source: &str, changed: usize) -> String {
    use std::ops::RangeInclusive;

    let config = crate::editorconfig::Config::default();
    crate::engine::run_format(
        &[entry],
        source,
        &config,
        Some(&[RangeInclusive::new(changed, changed)]),
    )
    .unwrap()
    .output
}
