//! The `.editorconfig` file format.

#[derive(Debug, Default)]
pub struct Section {
    pub pattern: String,
    pub properties: Vec<(String, String)>,
}

#[derive(Debug, Default)]
pub struct EditorConfigFile {
    pub root: bool,
    pub sections: Vec<Section>,
}

pub fn parse(text: &str) -> EditorConfigFile {
    let mut file = EditorConfigFile::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(pattern) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            file.sections.push(Section {
                pattern: pattern.to_string(),
                properties: Vec::new(),
            });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        match file.sections.last_mut() {
            Some(section) => section.properties.push((key, value)),
            None if key == "root" => file.root = value.eq_ignore_ascii_case("true"),
            None => {}
        }
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preamble_sections_and_comments() {
        let file = parse("# c\nroot = TRUE\n\n[*.{kt,kts}]\n; c\nIndent_Size = 2\n");
        assert!(file.root);
        assert_eq!(file.sections.len(), 1);
        assert_eq!(file.sections[0].pattern, "*.{kt,kts}");
        assert_eq!(
            file.sections[0].properties,
            [("indent_size".to_string(), "2".to_string())]
        );
    }
}
