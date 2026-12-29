//! Authored conversations: `content/dialogue/talks.json`, one for each `npc` encounter.
//!
//! A talk has one or more beats. In each, the character wonders aloud and the
//! player picks something to say. The first answer in the file is the one that
//! moves the talk on; every other one is a tempting idea with its consequence
//! as the reply, never a verdict. The order on screen is drawn from the seed.

use std::collections::HashMap;
use std::sync::Arc;

use nerd_json::Value;

/// Longest line a character may say, in characters (docs/CONTENT.md).
const LINE_LIMIT: usize = 140;

/// The cast by speaker id: name and role on the dialogue strip.
const CAST: [(&str, &str, &str); 8] = [
    ("amara", "Prof. Amara Okonkwo", "Director"),
    ("kenji", "Dr. Kenji Arai", "Computer scientist"),
    ("leyla", "Dr. Leyla Demir", "Mathematician"),
    ("sofia", "Dr. Sofia Reyes", "Biologist"),
    ("tobias", "Tobias Lindqvist", "Ranger"),
    ("mika", "Mika Aoyama", "Fellow student"),
    ("dara", "Dara Whitfield", "Tinkerer"),
    ("gauss", "Gauss", "Maintenance drone"),
];

/// Something the player can say, and what comes back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub say: String,
    pub reply: String,
}

/// One turn of the conversation; `answers[0]` moves it on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beat {
    pub says: String,
    pub answers: Vec<Answer>,
}

/// One authored conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    /// A cast id, or the name of a resident ("The canteen cook").
    pub speaker: String,
    pub beats: Vec<Beat>,
}

impl Talk {
    /// Name and role for the dialogue strip.
    pub fn introduction(&self) -> (&str, &str) {
        CAST.iter()
            .find(|(id, _, _)| *id == self.speaker)
            .map_or((self.speaker.as_str(), "Resident"), |(_, name, role)| {
                (name, role)
            })
    }

    /// Who the quest card sends the player to: "Mika", "Dr. Arai", "the canteen cook".
    pub fn addressed(&self) -> String {
        if let Some(rest) = self.speaker.strip_prefix("The ") {
            return format!("the {rest}");
        }
        let (name, _) = self.introduction();
        let mut words = name.split(' ');
        match (words.next(), words.next_back()) {
            (Some(title @ ("Dr." | "Prof.")), Some(family)) => format!("{title} {family}"),
            (Some(first), _) => first.to_owned(),
            _ => name.to_owned(),
        }
    }
}

/// Reads `talks.json` out of the embedded files, keyed by encounter id.
/// The error names the conversation and what is wrong with it.
pub fn parse_talks(files: &[(&str, &str)]) -> Result<HashMap<String, Arc<Talk>>, String> {
    let mut talks = HashMap::new();
    let Some((_, source)) = files.iter().find(|(path, _)| is_talks(path)) else {
        return Ok(talks);
    };
    let root = nerd_json::parse(source).map_err(|error| error.to_string())?;
    let Value::Obj(entries) = &root else {
        return Err("top level must be an object".to_owned());
    };
    for (id, entry) in entries {
        let talk = parse_talk(entry).map_err(|message| format!("{id}: {message}"))?;
        if talks.insert(id.clone(), Arc::new(talk)).is_some() {
            return Err(format!("{id}: appears twice"));
        }
    }
    Ok(talks)
}

/// True for the conversations file, which is not part of the line grammar.
pub fn is_talks(path: &str) -> bool {
    path.rsplit('/').next() == Some("talks.json")
}

fn parse_talk(entry: &Value) -> Result<Talk, String> {
    let speaker = line(entry, "speaker")?;
    if !CAST.iter().any(|(id, _, _)| *id == speaker) && !speaker.starts_with("The ") {
        return Err(format!("unknown speaker {speaker}"));
    }
    let mut beats = Vec::new();
    for beat in list(entry, "beats")? {
        let mut answers = Vec::new();
        for answer in list(beat, "answers")? {
            answers.push(Answer {
                say: line(answer, "say")?,
                reply: line(answer, "reply")?,
            });
        }
        // The page shows four choices, and one of them always leaves the talk.
        if !(2..=3).contains(&answers.len()) {
            return Err("a beat needs two or three answers".to_owned());
        }
        beats.push(Beat {
            says: line(beat, "says")?,
            answers,
        });
    }
    if beats.is_empty() {
        return Err("a talk needs at least one beat".to_owned());
    }
    Ok(Talk { speaker, beats })
}

fn list<'a>(value: &'a Value, key: &str) -> Result<&'a [Value], String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be a list"))
}

fn line(value: &Value, key: &str) -> Result<String, String> {
    let text = value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| format!("{key} is missing or empty"))?;
    if text.chars().any(|c| c.is_control() || c == '{' || c == '}') {
        return Err(format!("{key} holds a control character or a brace"));
    }
    if text.chars().count() > LINE_LIMIT {
        return Err(format!("{key} is longer than {LINE_LIMIT} characters"));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"enc.a": {"speaker": "kenji", "beats": [{"says": "Hm?",
        "answers": [{"say": "Yes.", "reply": "Good."}, {"say": "No.", "reply": "Oh."}]}]}}"#;

    fn parse(source: &str) -> Result<HashMap<String, Arc<Talk>>, String> {
        parse_talks(&[("dialogue/talks.json", source)])
    }

    #[test]
    fn talks_name_their_speaker() {
        let talks = parse(GOOD).unwrap();
        let talk = &talks["enc.a"];
        assert_eq!(
            talk.introduction(),
            ("Dr. Kenji Arai", "Computer scientist")
        );
        assert_eq!(talk.addressed(), "Dr. Arai");
        let speaker = |speaker: &str| Talk {
            speaker: speaker.to_owned(),
            beats: Vec::new(),
        };
        assert_eq!(speaker("mika").addressed(), "Mika");
        assert_eq!(speaker("gauss").addressed(), "Gauss");
        let cook = speaker("The canteen cook");
        assert_eq!(cook.addressed(), "the canteen cook");
        assert_eq!(cook.introduction(), ("The canteen cook", "Resident"));
        assert!(parse_talks(&[]).unwrap().is_empty());
    }

    #[test]
    fn mistakes_name_the_talk() {
        for (from, to, needle) in [
            ("kenji", "kevin", "unknown speaker kevin"),
            ("\"Hm?\"", "\"\"", "says is missing"),
            (
                ", {\"say\": \"No.\", \"reply\": \"Oh.\"}",
                "",
                "two or three answers",
            ),
            ("Good.", "{{m: x}}", "brace"),
        ] {
            let error = parse(&GOOD.replace(from, to)).expect_err(to);
            assert!(
                error.starts_with("enc.a: ") && error.contains(needle),
                "{error}"
            );
        }
        let long = GOOD.replace("Good.", &"long ".repeat(40));
        assert!(parse(&long).unwrap_err().contains("longer than 140"));
    }
}
