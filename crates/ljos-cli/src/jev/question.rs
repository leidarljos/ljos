//! What a judge is asked, what counts as an answer, and how the answers of
//! several judges become one.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

/// Questions a decision can do without. A reply that skips one of them
/// still answers the request.
const OPTIONAL: &[&str] = &["effort", "injection"];

/// One question of a request.
pub(super) struct Question<'a> {
    pub name: &'a str,
    pub instructions: &'a str,
    pub kind: Kind<'a>,
}

/// What a question takes for an answer.
pub(super) enum Kind<'a> {
    /// The probability that a statement is true.
    Noul { yes: &'a str, no: &'a str },
    /// One of the options, each a name and what it stands for.
    Choice(Vec<(&'a str, &'a str)>),
    /// A level of a scale that starts at 0, each with what it means.
    Score(Vec<&'a str>),
}

/// The questions in `body`, in the order they are asked.
pub(super) fn questions(body: &Value) -> Vec<Question<'_>> {
    body["questions"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, question)| Question {
            name,
            instructions: question["instructions"].as_str().unwrap_or(""),
            kind: Kind::of(question),
        })
        .collect()
}

impl<'a> Kind<'a> {
    fn of(question: &'a Value) -> Self {
        let criteria = &question["criteria"];
        match question["type"].as_str() {
            Some("choice") => Self::Choice(
                criteria
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, means)| (name.as_str(), means.as_str().unwrap_or("")))
                    .collect(),
            ),
            Some("score") => Self::Score(
                criteria
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|level| level.as_str().unwrap_or(""))
                    .collect(),
            ),
            _ => Self::Noul {
                yes: criteria["true"].as_str().unwrap_or(""),
                no: criteria["false"].as_str().unwrap_or(""),
            },
        }
    }

    /// The answer `given` holds, in the shape every backend's answers are
    /// kept in. `None` when it holds none.
    ///
    /// A judge that was told the shape in words can still vary it. A bare
    /// number, a boolean and either of them in quotes are read for what
    /// they say.
    pub(super) fn answer(&self, given: &Value) -> Option<Value> {
        match self {
            Self::Noul { .. } => probability(given.get("noul").unwrap_or(given)).map(noul),
            Self::Score(levels) => {
                number(given.get("score").unwrap_or(given)).map(|level| score(level, levels.len()))
            }
            Self::Choice(options) => {
                let known = |name: &str| options.iter().any(|(option, _)| *option == name);
                let weighed: Map<String, Value> = given
                    .get("probabilities")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter(|(name, p)| known(name) && p.as_f64().is_some_and(|p| p >= 0.0))
                    .map(|(name, p)| (name.clone(), p.clone()))
                    .collect();
                let said = given.get("choice").unwrap_or(given).as_str();
                match said {
                    Some(said) if known(said) && weighed.is_empty() => {
                        // A choice with no probabilities beside it is a sure one.
                        Some(choice(
                            said,
                            Map::from_iter([(said.to_string(), json!(1.0))]),
                        ))
                    }
                    Some(said) if known(said) => Some(choice(said, weighed)),
                    Some(_) => None,
                    None => likeliest(&weighed).map(|said| choice(&said, weighed)),
                }
            }
        }
    }
}

/// A probability as an answer.
pub(super) fn noul(p: f64) -> Value {
    json!({"type": "noul", "noul": p.clamp(0.0, 1.0)})
}

/// A level as an answer, held to a scale of `levels` levels.
pub(super) fn score(level: f64, levels: usize) -> Value {
    let top = levels.saturating_sub(1) as f64;
    json!({"type": "score", "score": level.clamp(0.0, top)})
}

/// A chosen option as an answer, with the probability of each.
///
/// A confidence the judge states is not used: every backend's is
/// [`concentration`] of the distribution.
pub(super) fn choice(said: &str, probabilities: Map<String, Value>) -> Value {
    let confidence = concentration(&probabilities).unwrap_or(0.0);
    json!({
        "type": "choice",
        "choice": said,
        "confidence": confidence,
        "probabilities": probabilities,
    })
}

/// The option with the most probability on it.
pub(super) fn likeliest(probabilities: &Map<String, Value>) -> Option<String> {
    probabilities
        .iter()
        .filter_map(|(name, p)| Some((name, p.as_f64()?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, _)| name.clone())
}

/// A number, also one in quotes. A percent sign makes it a hundredth.
pub(super) fn number(value: &Value) -> Option<f64> {
    let read = match value {
        Value::String(text) => match text.trim().strip_suffix('%') {
            Some(percent) => percent.trim().parse::<f64>().ok()? / 100.0,
            None => text.trim().parse().ok()?,
        },
        other => other.as_f64()?,
    };
    read.is_finite().then_some(read)
}

/// A probability: a boolean, `true` and `false` in quotes, a number up to 1,
/// or a percent over it. A number outside 0 to 100 is no probability.
fn probability(value: &Value) -> Option<f64> {
    let said =
        value.as_bool().or_else(
            || match value.as_str()?.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" => Some(true),
                "false" | "no" => Some(false),
                _ => None,
            },
        );
    if let Some(said) = said {
        return Some(f64::from(u8::from(said)));
    }
    let p = number(value)?;
    match p {
        p if (0.0..=1.0).contains(&p) => Some(p),
        p if (1.0..=100.0).contains(&p) => Some(p / 100.0),
        _ => None,
    }
}

/// The answers a judge gave to `body`, in one shape. A question it left out,
/// or answered with something else, stays missing.
#[must_use]
pub fn chat_answers(body: &Value, content: &Value) -> Value {
    let given = content.get("answers").unwrap_or(content);
    questions(body)
        .into_iter()
        .filter_map(|q| Some((q.name.to_string(), q.kind.answer(given.get(q.name)?)?)))
        .collect::<Map<_, _>>()
        .into()
}

/// The questions of `body` that `answers` does not settle, less the ones a
/// decision can do without.
pub(super) fn unanswered(body: &Value, answers: &Value) -> Vec<String> {
    questions(body)
        .into_iter()
        .filter(|q| !OPTIONAL.contains(&q.name))
        .filter(|q| answers.get(q.name).and_then(|a| q.kind.answer(a)).is_none())
        .map(|q| q.name.to_string())
        .collect()
}

/// Choice confidence, the same cut on every backend:
/// `(K·p_max − 1)/(K − 1)`. One when all the mass is on one option, zero
/// when it is spread evenly. `None` for fewer than two options.
#[must_use]
pub fn concentration(probs: &Map<String, Value>) -> Option<f64> {
    let p: Vec<f64> = probs.values().filter_map(Value::as_f64).collect();
    let k = p.len();
    if k < 2 {
        return None;
    }
    let total: f64 = p.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let p_max = p.iter().map(|x| x / total).fold(0.0_f64, f64::max);
    Some(((k as f64) * p_max - 1.0) / (k as f64 - 1.0))
}

/// The least a pooled judge can put on an outcome, so one sure answer does
/// not outweigh every other judge.
const EPS: f64 = 0.01;

/// Each question's answers pooled across judges, weighted. A question no
/// judge answered stays missing, so the parser refuses the pool as it
/// refuses a partial reply.
///
/// A probability is the weighted mean of the log-odds, a choice the
/// normalised weighted geometric mean of the distributions, a score the
/// weighted mean.
#[must_use]
pub fn pool(body: &Value, replies: &[(f64, Value)]) -> Value {
    questions(body)
        .into_iter()
        .filter_map(|q| {
            let given: Vec<(f64, &Value)> = replies
                .iter()
                .filter_map(|(weight, answers)| Some((*weight, answers.get(q.name)?)))
                .collect();
            Some((q.name.to_string(), q.kind.pooled(&given)?))
        })
        .collect::<Map<_, _>>()
        .into()
}

impl Kind<'_> {
    fn pooled(&self, given: &[(f64, &Value)]) -> Option<Value> {
        match self {
            Self::Noul { .. } => {
                let odds = weighted_mean(given, |a| {
                    let p = a["noul"].as_f64()?.clamp(EPS, 1.0 - EPS);
                    Some((p / (1.0 - p)).ln())
                })?;
                Some(noul(1.0 / (1.0 + (-odds).exp())))
            }
            Self::Score(_) => weighted_mean(given, |a| a["score"].as_f64())
                .map(|level| json!({"type": "score", "score": level})),
            Self::Choice(options) => {
                let raw: BTreeMap<&str, f64> = options
                    .iter()
                    .filter_map(|(name, _)| {
                        let log = weighted_mean(given, |a| {
                            let p = a["probabilities"].as_object()?.get(*name);
                            Some(p.and_then(Value::as_f64).unwrap_or(0.0).max(EPS).ln())
                        })?;
                        Some((*name, log.exp()))
                    })
                    .collect();
                let total: f64 = raw.values().sum();
                let probabilities: Map<String, Value> = raw
                    .iter()
                    .map(|(name, p)| ((*name).to_string(), json!(p / total)))
                    .collect();
                let said = likeliest(&probabilities)?;
                let confidence = concentration(&probabilities).unwrap_or(1.0);
                Some(json!({
                    "type": "choice",
                    "choice": said,
                    "confidence": confidence,
                    "probabilities": probabilities,
                }))
            }
        }
    }
}

/// The weighted mean of what `read` finds in each answer. `None` when it
/// finds nothing with weight on it.
fn weighted_mean(given: &[(f64, &Value)], read: impl Fn(&Value) -> Option<f64>) -> Option<f64> {
    let (sum, weight) = given
        .iter()
        .filter_map(|(weight, answer)| Some((*weight, read(answer)?)))
        .fold((0.0, 0.0), |(sum, total), (weight, x)| {
            (sum + weight * x, total + weight)
        });
    (weight > 0.0).then(|| sum / weight)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Value {
        json!({"questions": {
            "holds": {"type": "noul", "instructions": "?", "criteria": {"true": "y", "false": "n"}},
            "pick": {"type": "choice", "instructions": "?", "criteria": {"age": "a", "gpg": "g"}},
            "effort": {"type": "score", "instructions": "?", "criteria": ["none", "some", "much"]},
        }})
    }

    /// A small model told to give a probability often writes `"false"`.
    #[test]
    fn a_quoted_answer_is_read_for_what_it_says() {
        let _env_read = crate::test_env_read_lock();
        let read = |given: Value| {
            chat_answers(&body(), &json!({"answers": {"holds": given}}))["holds"]["noul"].as_f64()
        };
        assert_eq!(read(json!("false")), Some(0.0));
        assert_eq!(read(json!(" Yes ")), Some(1.0));
        assert_eq!(read(json!("0.8")), Some(0.8));
        assert_eq!(read(json!("80%")), Some(0.8));
        assert_eq!(read(json!(80)), Some(0.8), "over 1 is a percent");
        assert_eq!(read(json!({"noul": true})), Some(1.0));
        assert_eq!(read(json!("likely")), None);
        assert_eq!(read(json!(-3)), None);
        assert_eq!(read(json!(400)), None);
        assert_eq!(read(Value::Null), None);
    }

    #[test]
    fn a_choice_is_read_from_its_name_or_its_probabilities() {
        let _env_read = crate::test_env_read_lock();
        let read = |given: Value| chat_answers(&body(), &json!({"pick": given}))["pick"].clone();
        assert_eq!(read(json!("gpg"))["probabilities"]["gpg"], 1.0);
        let weighed = read(json!({"probabilities": {"age": 0.7, "gpg": 0.3, "rsa": 9.0}}));
        assert_eq!(weighed["choice"], "age");
        assert!(weighed["probabilities"].get("rsa").is_none(), "{weighed}");
        assert!(read(json!({"choice": "rsa", "probabilities": {"age": 1.0}})).is_null());
        assert!(read(json!({"probabilities": {}})).is_null());
    }

    #[test]
    fn only_a_question_the_decision_needs_counts_as_unanswered() {
        let _env_read = crate::test_env_read_lock();
        let answers = chat_answers(&body(), &json!({"holds": 0.4, "pick": "age"}));
        assert!(
            unanswered(&body(), &answers).is_empty(),
            "effort can stay out"
        );
        let answers = chat_answers(&body(), &json!({"effort": 2, "pick": "rsa"}));
        assert_eq!(unanswered(&body(), &answers), ["holds", "pick"]);
    }
}
