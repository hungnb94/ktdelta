#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeStyle {
    AndroidStudio,
    IntellijIdea,
    #[default]
    KtlintOfficial,
}

impl CodeStyle {
    /// An unknown value means the default style.
    pub fn parse(value: &str) -> CodeStyle {
        match value {
            "android_studio" => CodeStyle::AndroidStudio,
            "intellij_idea" => CodeStyle::IntellijIdea,
            _ => CodeStyle::KtlintOfficial,
        }
    }

    pub fn pick<T>(self, android_studio: T, intellij_idea: T, ktlint_official: T) -> T {
        match self {
            CodeStyle::AndroidStudio => android_studio,
            CodeStyle::IntellijIdea => intellij_idea,
            CodeStyle::KtlintOfficial => ktlint_official,
        }
    }
}
