use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug)]
pub struct Coverage {
    kind: String,
    headline: String,
    terms: HashSet<String>,
    context: HashSet<String>,
    numbers: HashSet<String>,
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn term(word: &str) -> Option<String> {
    let normalized = match word {
        "a" | "an" | "the" | "and" | "or" | "for" | "of" | "in" | "on" | "at" | "to"
        | "by" | "with" | "as" | "from" | "over" | "about" | "against" | "amid" | "after" | "before"
        | "is" | "are" | "was" | "were" | "be" | "has" | "have" | "its" | "their"
        | "says" | "said" | "reports" | "reported" | "claims" | "claimed" => return None,
        "stolen" | "steals" | "theft" | "stealing" | "stole" => "steal",
        "cyberattack" | "cyberattacks" | "breach" | "hack" | "hacked" => "breach",
        "testimony" | "testifies" | "testified" | "testifying" => "testify",
        "ceo" | "ceos" | "executives" => "executive",
        "questions" | "questioned" => "question",
        "charges" | "charged" => "charge",
        "alleges" | "alleged" | "allegedly" => "allege",
        _ => word,
    };
    if normalized.len() > 4 && normalized.ends_with("ies") {
        return Some(format!("{}y", &normalized[..normalized.len() - 3]));
    }
    if normalized.len() > 4 && normalized.ends_with('s') && !normalized.ends_with("ss") {
        return Some(normalized[..normalized.len() - 1].to_owned());
    }
    Some(normalized.to_owned())
}

fn terms(text: &str) -> HashSet<String> {
    words(text).filter_map(|word| term(&word)).collect()
}

impl Coverage {
    pub fn new(value: &Value) -> Self {
        let headline = value["headline"].as_str().unwrap_or("");
        let context = value["summary"]
            .as_str()
            .or_else(|| value["angle"].as_str())
            .unwrap_or("");
        Self {
            kind: if value["kind"] == "opinion" { "opinion" } else { "news" }.into(),
            headline: words(headline).collect::<Vec<_>>().join(" "),
            terms: terms(headline),
            context: terms(context),
            numbers: words(headline).filter(|word| word.chars().all(|c| c.is_ascii_digit())).collect(),
        }
    }

    pub fn same_as(&self, other: &Self) -> bool {
        if self.kind != other.kind || self.headline.is_empty() || other.headline.is_empty() {
            return false;
        }
        if self.headline == other.headline {
            return true;
        }
        if !self.numbers.is_empty() && !other.numbers.is_empty() && self.numbers != other.numbers {
            return false;
        }
        let overlap = self.terms.intersection(&other.terms).count();
        let shorter = self.terms.len().min(other.terms.len());
        let longer = self.terms.len().max(other.terms.len());
        if overlap >= 4 && overlap * 4 >= shorter * 3 && overlap * 20 >= longer * 11 {
            return true;
        }
        let context_overlap = self.context.intersection(&other.context).count();
        if overlap >= 4 && overlap * 5 >= shorter * 4 && overlap * 2 >= longer && context_overlap >= 2 {
            return true;
        }
        let smaller_context = self.context.len().min(other.context.len());
        let larger_context = self.context.len().max(other.context.len());
        overlap >= 2 && overlap * 3 >= shorter * 2
            && context_overlap >= 6
            && context_overlap * 3 >= smaller_context * 2
            && context_overlap * 2 >= larger_context
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn news(headline: &str, summary: &str) -> Coverage {
        Coverage::new(&json!({"headline":headline,"summary":summary,"kind":"news"}))
    }

    #[test]
    fn recognises_close_headline_paraphrases() {
        assert!(news("Google Says Gemini AI Code Stolen in Cyberattack", "")
            .same_as(&news("Google Reports AI Code Theft in Security Breach", "")));
        assert!(news("Singapore Alleges Criminal Charges Against Megaspeed", "Singapore authorities allege Megaspeed violated anti-corruption law")
            .same_as(&news("Singapore Charges Megaspeed With Alleged Illegal Transfer Of Nvidia Servers", "Singapore has charged Megaspeed with alleged illegal transfer of Nvidia servers")));
        assert!(news("Judge Questions Trump's Paid Access to Truth Social Posts", "")
            .same_as(&news("Federal Judge Questions Constitutionality of Paid Early Access to Trump's Social Posts", "")));
    }

    #[test]
    fn preserves_distinct_coverage() {
        assert!(!news("Edition story 1", "").same_as(&news("Edition story 2", "")));
        assert!(!news("Stadium crush leaves 21 dead in Cameroon", "")
            .same_as(&news("Stadium crush leaves 12 dead in Cameroon", "")));
        assert!(!news("Israel strikes Hezbollah weapons shipment", "")
            .same_as(&news("Hezbollah commander killed in Israeli strike", "")));
        assert!(!news("Court approves election challenge in France", "")
            .same_as(&news("Court rejects election challenge in Germany", "")));
        assert!(!news("Government approves new tax plan", "").same_as(&Coverage::new(
            &json!({"headline":"Government approves new tax plan","kind":"opinion"})
        )));
    }
}
