//! HTTP client for LM Studio (OpenAI-compatible API).
use crate::prompt::{ChatMessage, TaskPrompt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use voice_core::{rules, PersonalDictionary, PolishError, Polisher, WritingTask};

const TEMPERATURE: f64 = 0.2;

/// `Polisher` backed by LM Studio's `/chat/completions` endpoint.
#[derive(Debug, Clone)]
pub struct LmStudioPolisher {
    base_url: String,
    model: String,
    timeout: Duration,
    agent: ureq::Agent,
}

impl LmStudioPolisher {
    /// `base_url` like `http://localhost:1234/v1`; an empty `model` uses whatever is loaded.
    pub fn new(base_url: String, model: String) -> Self {
        let timeout = rules::ASSISTANT_TIMEOUT;
        Self {
            base_url: normalize(&base_url),
            model,
            timeout,
            agent: agent(timeout),
        }
    }

    /// Overrides the overall request timeout (default `rules::ASSISTANT_TIMEOUT`).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self.agent = agent(timeout);
        self
    }

    fn request_body(&self, messages: &[ChatMessage]) -> Value {
        let mut body = json!({
            "messages": messages,
            "temperature": TEMPERATURE,
            "stream": false,
        });
        if !self.model.trim().is_empty() {
            body["model"] = Value::String(self.model.clone());
        }
        body
    }
}

impl Polisher for LmStudioPolisher {
    fn polish(
        &self,
        task: &WritingTask<'_>,
        dictionary: &PersonalDictionary,
    ) -> Result<String, PolishError> {
        let prompt = TaskPrompt::new(task, dictionary);
        let body = self.request_body(prompt.messages());
        let url = format!("{}/chat/completions", self.base_url);
        let reply: Reply = self
            .agent
            .post(&url)
            .send_json(&body)
            .map_err(unreachable)?
            .body_mut()
            .read_json()
            .map_err(body_error)?;
        let content = reply
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .map(|c| prompt.clean_reply(&c))
            .unwrap_or_default();
        if content.is_empty() {
            return Err(PolishError::InvalidResponse("empty answer".into()));
        }
        Ok(content)
    }
}

/// Lists the model identifiers the assistant offers, for the settings screen.
pub fn list_models(base_url: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/models", normalize(base_url));
    let list: ModelList = agent(rules::ASSISTANT_TIMEOUT)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| format!("unreadable model list: {e}"))?;
    Ok(list.data.into_iter().map(|m| m.id).collect())
}

fn normalize(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_string()
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn unreachable(e: ureq::Error) -> PolishError {
    PolishError::Unreachable(e.to_string())
}

/// Reading the answer can fail because it is not valid JSON (an unusable answer) or
/// because the assistant stalled or dropped the connection mid-answer (unreachable).
fn body_error(e: ureq::Error) -> PolishError {
    match e {
        ureq::Error::Json(e) => PolishError::InvalidResponse(format!("unreadable answer: {e}")),
        other => unreachable(other),
    }
}

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

#[derive(Deserialize)]
struct ModelList {
    #[serde(default)]
    data: Vec<ModelInfo>,
}

#[derive(Deserialize)]
struct ModelInfo {
    id: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use tiny_http::{Response, Server};

    /// Serves one canned response per request and records request bodies.
    struct Fake {
        base: String,
        bodies: Arc<Mutex<Vec<String>>>,
        paths: Arc<Mutex<Vec<String>>>,
    }

    fn serve(status: u16, body: &'static str, delay: Duration) -> Fake {
        let server = Server::http("127.0.0.1:0").expect("bind test server");
        let base = format!(
            "http://127.0.0.1:{}/v1",
            server.server_addr().to_ip().expect("ip").port()
        );
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let paths = Arc::new(Mutex::new(Vec::new()));
        let (b, p) = (bodies.clone(), paths.clone());
        thread::spawn(move || {
            for mut req in server.incoming_requests() {
                let mut s = String::new();
                let _ = req.as_reader().read_to_string(&mut s);
                b.lock().expect("lock").push(s);
                p.lock().expect("lock").push(req.url().to_string());
                thread::sleep(delay);
                let _ = req.respond(Response::from_string(body).with_status_code(status));
            }
        });
        Fake {
            base,
            bodies,
            paths,
        }
    }

    fn chat(content: &str) -> &'static str {
        let s = json!({"choices":[{"message":{"role":"assistant","content":content}}]}).to_string();
        Box::leak(s.into_boxed_str())
    }

    fn polisher(fake: &Fake) -> LmStudioPolisher {
        LmStudioPolisher::new(fake.base.clone(), "qwen".into())
    }

    fn no_dict() -> PersonalDictionary {
        PersonalDictionary::default()
    }

    fn clean_up(heard: &str) -> WritingTask<'_> {
        WritingTask::CleanUp { heard }
    }

    fn sent_messages(fake: &Fake) -> Vec<Value> {
        let sent: Value =
            serde_json::from_str(&fake.bodies.lock().expect("lock")[0]).expect("json");
        sent["messages"].as_array().expect("messages").clone()
    }

    #[test]
    fn translation_request_carries_the_translation_prompt_and_heard_words() {
        let fake = serve(200, chat("I'll fix this bug next week."), Duration::ZERO);
        let out = polisher(&fake).polish(
            &WritingTask::TranslateToEnglish {
                heard: "這個 bug 我下週修",
            },
            &no_dict(),
        );
        assert_eq!(out, Ok("I'll fix this bug next week.".to_string()));
        let msgs = sent_messages(&fake);
        assert!(msgs[0]["content"]
            .as_str()
            .expect("system")
            .contains("natural, fluent English"));
        assert_eq!(
            msgs.last().expect("last")["content"],
            "<transcript>這個 bug 我下週修</transcript>"
        );
    }

    #[test]
    fn ask_ai_with_selection_carries_instruction_and_selection() {
        let fake = serve(200, chat("We have a meeting tomorrow."), Duration::ZERO);
        let out = polisher(&fake).polish(
            &WritingTask::AskAi {
                instruction: "translate to English",
                selection: Some("我們明天開會"),
            },
            &no_dict(),
        );
        assert_eq!(out, Ok("We have a meeting tomorrow.".to_string()));
        assert_eq!(
            sent_messages(&fake).last().expect("last")["content"],
            "<instruction>translate to English</instruction>\n<selection>我們明天開會</selection>"
        );
    }

    #[test]
    fn ask_ai_without_selection_carries_instruction_only_and_strips_echoed_instruction() {
        let fake = serve(
            200,
            chat("<instruction>幫我寫一句早安</instruction>\n早安，祝你今天順心！"),
            Duration::ZERO,
        );
        let out = polisher(&fake).polish(
            &WritingTask::AskAi {
                instruction: "幫我寫一句早安",
                selection: None,
            },
            &no_dict(),
        );
        assert_eq!(out, Ok("早安，祝你今天順心！".to_string()));
        assert_eq!(
            sent_messages(&fake).last().expect("last")["content"],
            "<instruction>幫我寫一句早安</instruction>"
        );
    }

    #[test]
    fn edit_answer_loses_echoed_tags() {
        let fake = serve(
            200,
            chat("<instruction>translate to English</instruction>\n<selection>We have a meeting tomorrow.</selection>"),
            Duration::ZERO,
        );
        let out = polisher(&fake).polish(
            &WritingTask::AskAi {
                instruction: "translate to English",
                selection: Some("我們明天開會"),
            },
            &no_dict(),
        );
        assert_eq!(out, Ok("We have a meeting tomorrow.".to_string()));
    }

    #[test]
    fn cleanup_answer_loses_an_echoed_transcript_tag() {
        let fake = serve(
            200,
            chat("<transcript>我們開會。</transcript>"),
            Duration::ZERO,
        );
        assert_eq!(
            polisher(&fake).polish(&clean_up("我们开会"), &no_dict()),
            Ok("我們開會。".to_string())
        );
    }

    #[test]
    fn edit_answer_that_is_only_an_echoed_instruction_is_invalid() {
        let fake = serve(
            200,
            chat("<instruction>shorten</instruction>"),
            Duration::ZERO,
        );
        let out = polisher(&fake).polish(
            &WritingTask::AskAi {
                instruction: "shorten",
                selection: Some("long text"),
            },
            &no_dict(),
        );
        assert!(
            matches!(out, Err(PolishError::InvalidResponse(_))),
            "{out:?}"
        );
    }

    #[test]
    fn returns_cleaned_text_on_success() {
        let fake = serve(200, chat("The meeting is at 4 tomorrow."), Duration::ZERO);
        let out = polisher(&fake).polish(&clean_up("um meeting at 4"), &no_dict());
        assert_eq!(out, Ok("The meeting is at 4 tomorrow.".to_string()));
        assert_eq!(fake.paths.lock().expect("lock")[0], "/v1/chat/completions");
    }

    #[test]
    fn request_carries_model_temperature_no_stream_and_transcript() {
        let fake = serve(200, chat("ok"), Duration::ZERO);
        polisher(&fake)
            .polish(&clean_up("hello there"), &no_dict())
            .expect("ok");
        let sent: Value =
            serde_json::from_str(&fake.bodies.lock().expect("lock")[0]).expect("json");
        assert_eq!(sent["model"], "qwen");
        assert_eq!(sent["temperature"], 0.2);
        assert_eq!(sent["stream"], false);
        let msgs = sent["messages"].as_array().expect("messages");
        assert_eq!(
            msgs.last().expect("last")["content"],
            "<transcript>hello there</transcript>"
        );
    }

    #[test]
    fn dictionary_words_reach_the_request() {
        let fake = serve(200, chat("ok"), Duration::ZERO);
        let mut d = PersonalDictionary::default();
        d.add("Cafler");
        polisher(&fake)
            .polish(&clean_up("caffler"), &d)
            .expect("ok");
        assert!(fake.bodies.lock().expect("lock")[0].contains("Always spell these exactly: Cafler"));
    }

    #[test]
    fn empty_model_is_omitted() {
        let fake = serve(200, chat("ok"), Duration::ZERO);
        LmStudioPolisher::new(fake.base.clone(), String::new())
            .polish(&clean_up("x"), &no_dict())
            .expect("ok");
        let sent: Value =
            serde_json::from_str(&fake.bodies.lock().expect("lock")[0]).expect("json");
        assert!(sent.get("model").is_none());
    }

    #[test]
    fn trailing_slash_in_base_url_is_tolerated() {
        let fake = serve(200, chat("ok"), Duration::ZERO);
        let p = LmStudioPolisher::new(format!("{}/", fake.base), "m".into());
        assert!(p.polish(&clean_up("x"), &no_dict()).is_ok());
        assert_eq!(fake.paths.lock().expect("lock")[0], "/v1/chat/completions");
    }

    #[test]
    fn strips_reasoning_quotes_and_fences() {
        let fake = serve(200, chat("<think>plan</think>\n\"Hello.\""), Duration::ZERO);
        assert_eq!(
            polisher(&fake).polish(&clean_up("hello"), &no_dict()),
            Ok("Hello.".into())
        );
    }

    #[test]
    fn empty_content_is_invalid_response() {
        for body in [
            chat(""),
            chat("   "),
            chat("<think>only thoughts</think>"),
            r#"{"choices":[{"message":{"content":null}}]}"#,
            r#"{"choices":[]}"#,
            r#"{}"#,
        ] {
            let fake = serve(200, body, Duration::ZERO);
            let out = polisher(&fake).polish(&clean_up("x"), &no_dict());
            assert!(
                matches!(out, Err(PolishError::InvalidResponse(_))),
                "{body}: {out:?}"
            );
        }
    }

    #[test]
    fn unparsable_body_is_invalid_response() {
        let fake = serve(200, "not json", Duration::ZERO);
        let out = polisher(&fake).polish(&clean_up("x"), &no_dict());
        assert!(matches!(out, Err(PolishError::InvalidResponse(_))));
    }

    #[test]
    fn non_success_status_is_unreachable() {
        for status in [404, 500, 503] {
            let fake = serve(status, "boom", Duration::ZERO);
            let out = polisher(&fake).polish(&clean_up("x"), &no_dict());
            assert!(
                matches!(out, Err(PolishError::Unreachable(_))),
                "{status}: {out:?}"
            );
        }
    }

    #[test]
    fn connection_refused_is_unreachable() {
        let port = TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr")
            .port();
        let p = LmStudioPolisher::new(format!("http://127.0.0.1:{port}/v1"), "m".into());
        assert!(matches!(
            p.polish(&clean_up("x"), &no_dict()),
            Err(PolishError::Unreachable(_))
        ));
    }

    #[test]
    fn slow_answer_times_out_as_unreachable() {
        let fake = serve(200, chat("late"), Duration::from_millis(1500));
        let p = polisher(&fake).with_timeout(Duration::from_millis(200));
        let started = std::time::Instant::now();
        let out = p.polish(&clean_up("x"), &no_dict());
        assert!(matches!(out, Err(PolishError::Unreachable(_))), "{out:?}");
        assert!(started.elapsed() < Duration::from_millis(1400));
    }

    #[test]
    fn answer_that_stalls_midway_is_unreachable() {
        use std::io::{Read, Write};
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        thread::spawn(move || {
            if let Ok((mut conn, _)) = listener.accept() {
                let mut buf = [0u8; 65536];
                let _ = conn.read(&mut buf);
                let _ = conn.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                      Content-Length: 200\r\n\r\n{\"choi",
                );
                let _ = conn.flush();
                thread::sleep(Duration::from_millis(1500));
            }
        });
        let p = LmStudioPolisher::new(format!("http://127.0.0.1:{port}/v1"), "m".into())
            .with_timeout(Duration::from_millis(300));
        let out = p.polish(&clean_up("x"), &no_dict());
        assert!(matches!(out, Err(PolishError::Unreachable(_))), "{out:?}");
    }

    #[test]
    fn reuses_client_across_consecutive_requests() {
        let fake = serve(200, chat("Ready."), Duration::ZERO);
        let p = polisher(&fake);
        assert_eq!(
            p.polish(&clean_up("first"), &no_dict()),
            Ok("Ready.".into())
        );
        assert_eq!(
            p.polish(&clean_up("second"), &no_dict()),
            Ok("Ready.".into())
        );
        assert_eq!(fake.bodies.lock().expect("lock").len(), 2);
    }

    #[test]
    fn default_timeout_is_the_business_rule() {
        let p = LmStudioPolisher::new("http://x/v1".into(), String::new());
        assert_eq!(p.timeout, rules::ASSISTANT_TIMEOUT);
    }

    #[test]
    fn lists_model_ids() {
        let fake = serve(
            200,
            r#"{"data":[{"id":"qwen2.5-7b-instruct"},{"id":"llama-3"}]}"#,
            Duration::ZERO,
        );
        assert_eq!(
            list_models(&fake.base),
            Ok(vec![
                "qwen2.5-7b-instruct".to_string(),
                "llama-3".to_string()
            ])
        );
        assert_eq!(fake.paths.lock().expect("lock")[0], "/v1/models");
    }

    #[test]
    fn list_models_without_data_is_empty() {
        let fake = serve(200, "{}", Duration::ZERO);
        assert_eq!(list_models(&format!("{}/", fake.base)), Ok(vec![]));
    }

    #[test]
    fn list_models_reports_failures() {
        let fake = serve(500, "x", Duration::ZERO);
        assert!(list_models(&fake.base).is_err());
        let fake = serve(200, "garbage", Duration::ZERO);
        assert!(list_models(&fake.base).is_err());
    }
}
