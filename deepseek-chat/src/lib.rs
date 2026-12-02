//! First-class WebAssembly Component Model port of `deepseek-ai/chat-demo`
//! running natively in Servo via `servo:dom@0.1.0` (zero JavaScript).

mod api;
mod i18n;
mod markdown;
mod styles;

use std::cell::RefCell;
use std::collections::HashMap;

use base64::Engine as _;

wit_bindgen::generate!({
    world: "app",
    path: "wit/servo_dom.wit",
});

use api::{ApiProtocol, ChatTurn, build_chat_request, parse_chat_response};
use i18n::Lang;
use servo::dom::console;
use servo::dom::document::{self, Element};
use servo::dom::fetch;

const MAX_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone)]
struct Attachment {
    name: String,
    mime: String,
    base64: String,
    data_url: String,
}

#[derive(Clone)]
struct AssistantVariant {
    thinking: Option<String>,
    content: String,
    thinking_open: bool,
}

#[derive(Clone)]
struct MessagePair {
    user_text: String,
    user_image_url: Option<String>,
    user_image_b64: Option<String>,
    user_image_mime: Option<String>,
    /// Supports regenerating replies & switching branches (`< 1 / N >`).
    replies: Vec<AssistantVariant>,
    active_reply: usize,
}

#[derive(Clone)]
struct Session {
    id: u32,
    title: String,
    pairs: Vec<MessagePair>,
}

enum PendingRequest {
    Chat {
        session_id: u32,
        pair_index: usize,
        protocol: ApiProtocol,
    },
    VerifyKey,
}

struct AppState {
    lang: Lang,
    dark_theme: bool,
    sider_collapsed: bool,
    deep_think: bool,
    web_search: bool,
    settings_open: bool,

    protocol: ApiProtocol,
    base_url: String,
    api_key: String,
    model: String,

    sessions: Vec<Session>,
    active_session_id: u32,
    next_session_id: u32,

    draft: String,
    attachment: Option<Attachment>,
    loading: bool,
    active_request_id: Option<u32>,
    error: Option<String>,
    verify_status: Option<Result<String, String>>,
    pending: HashMap<u32, PendingRequest>,
}

impl AppState {
    fn new() -> Self {
        let initial_session = Session {
            id: 1,
            title: "New chat".to_string(),
            pairs: Vec::new(),
        };
        Self {
            lang: Lang::En,
            dark_theme: true,
            sider_collapsed: false,
            deep_think: false,
            web_search: false,
            settings_open: false,
            protocol: ApiProtocol::DeepSeekOpenAi,
            base_url: "https://api.deepseek.com".to_string(),
            api_key: String::new(),
            model: "deepseek-chat".to_string(),
            sessions: vec![initial_session],
            active_session_id: 1,
            next_session_id: 2,
            draft: String::new(),
            attachment: None,
            loading: false,
            active_request_id: None,
            error: None,
            verify_status: None,
            pending: HashMap::new(),
        }
    }

    fn active_session(&self) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == self.active_session_id)
    }

    fn active_session_mut(&mut self) -> Option<&mut Session> {
        self.sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
    }

    fn create_new_session(&mut self) {
        let id = self.next_session_id;
        self.next_session_id += 1;
        let title = i18n::t(self.lang).new_chat.to_string();
        self.sessions.insert(
            0,
            Session {
                id,
                title,
                pairs: Vec::new(),
            },
        );
        self.active_session_id = id;
        self.error = None;
        self.draft.clear();
        self.attachment = None;
    }

    fn delete_session(&mut self, id: u32) {
        self.sessions.retain(|s| s.id != id);
        if self.sessions.is_empty() {
            self.create_new_session();
        } else if self.active_session_id == id {
            self.active_session_id = self.sessions[0].id;
        }
    }

    fn send_prompt(&mut self, text: String) {
        let trimmed = text.trim().to_string();
        if (trimmed.is_empty() && self.attachment.is_none()) || self.loading {
            return;
        }
        if self.protocol != ApiProtocol::Ollama && self.api_key.trim().is_empty() {
            self.settings_open = true;
            self.error = Some(i18n::t(self.lang).no_key_hint.to_string());
            return;
        }

        let att = self.attachment.take();
        self.draft.clear();
        self.error = None;

        let session_id = self.active_session_id;
        let pair_index = if let Some(session) = self.active_session_mut() {
            if session.pairs.is_empty() && !trimmed.is_empty() {
                session.title = trimmed.chars().take(28).collect();
            }
            session.pairs.push(MessagePair {
                user_text: trimmed,
                user_image_url: att.as_ref().map(|a| a.data_url.clone()),
                user_image_b64: att.as_ref().map(|a| a.base64.clone()),
                user_image_mime: att.as_ref().map(|a| a.mime.clone()),
                replies: Vec::new(),
                active_reply: 0,
            });
            session.pairs.len() - 1
        } else {
            return;
        };

        self.dispatch_chat(session_id, pair_index);
    }

    fn regenerate_pair(&mut self, pair_index: usize) {
        if self.loading {
            return;
        }
        self.error = None;
        let session_id = self.active_session_id;
        self.dispatch_chat(session_id, pair_index);
    }

    fn dispatch_chat(&mut self, session_id: u32, pair_index: usize) {
        let Some(session) = self.sessions.iter().find(|s| s.id == session_id) else {
            return;
        };
        let mut turns = Vec::new();
        for (idx, pair) in session.pairs.iter().enumerate() {
            if idx > pair_index {
                break;
            }
            turns.push(ChatTurn {
                is_user: true,
                text: pair.user_text.clone(),
                image_base64: pair.user_image_b64.clone(),
                image_mime: pair.user_image_mime.clone(),
            });
            if idx < pair_index {
                if let Some(reply) = pair.replies.get(pair.active_reply) {
                    turns.push(ChatTurn {
                        is_user: false,
                        text: reply.content.clone(),
                        image_base64: None,
                        image_mime: None,
                    });
                }
            }
        }

        let req = build_chat_request(
            self.protocol,
            &self.base_url,
            &self.api_key,
            &self.model,
            self.deep_think,
            &turns,
        );
        let req_id = fetch::fetch(&req.url, "POST", &req.headers, Some(&req.body));
        self.loading = true;
        self.active_request_id = Some(req_id);
        self.pending.insert(
            req_id,
            PendingRequest::Chat {
                session_id,
                pair_index,
                protocol: self.protocol,
            },
        );
    }

    fn verify_key(&mut self) {
        let base = self.base_url.trim_end_matches('/');
        let url = if self.protocol == ApiProtocol::Ollama {
            format!("{base}/api/tags")
        } else if base.ends_with("/v1") {
            format!("{base}/models")
        } else {
            format!("{base}/v1/models")
        };
        let mut headers = Vec::new();
        if !self.api_key.trim().is_empty() {
            headers.push((
                "Authorization".to_string(),
                format!("Bearer {}", self.api_key.trim()),
            ));
        }
        let req_id = fetch::fetch(&url, "GET", &headers, None);
        self.verify_status = Some(Ok("Verifying…".to_string()));
        self.pending.insert(req_id, PendingRequest::VerifyKey);
    }
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn el(tag: &str, class: &str) -> Element {
    let e = document::create_element(tag).expect("create_element failed");
    if !class.is_empty() {
        e.set_attribute("class", class);
    }
    e
}

fn btn(label: &str, class: &str, handler: &str) -> Element {
    let b = el("button", class);
    b.set_text_content(label);
    b.add_event_listener("click", handler);
    b
}

fn ensure_stylesheet() {
    if document::get_element_by_id("ds-wasm-style").is_ok() {
        return;
    }
    let style = el("style", "");
    style.set_attribute("id", "ds-wasm-style");
    style.set_text_content(styles::STYLESHEET);
    if let Ok(head) = document::get_head() {
        head.append_child(&style);
    } else if let Ok(body) = document::get_body() {
        body.append_child(&style);
    }
}

fn render() {
    APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(state) = borrow.as_ref() else {
            return;
        };

        ensure_stylesheet();
        let body = document::get_body().expect("document has no body");
        if state.dark_theme {
            body.set_attribute("data-ds-dark-theme", "true");
        } else {
            body.remove_attribute("data-ds-dark-theme");
        }

        let root = match document::get_element_by_id("ds-root") {
            Ok(existing) => {
                existing.set_text_content("");
                existing
            },
            Err(_) => {
                let r = el("div", "");
                r.set_attribute("id", "ds-root");
                body.append_child(&r);
                r
            },
        };

        let s = i18n::t(state.lang);
        let app = el("div", "ds-app");

        // --- Sidebar ---
        let sider = el(
            "aside",
            if state.sider_collapsed {
                "ds-sider ds-sider-collapsed"
            } else {
                "ds-sider"
            },
        );
        let sider_top = el("div", "ds-sider-top");
        if !state.sider_collapsed {
            let brand = el("div", "ds-brand");
            let logo = el("div", "ds-logo");
            logo.set_text_content("D");
            let title = el("span", "");
            title.set_text_content(s.app_title);
            brand.append_child(&logo);
            brand.append_child(&title);
            sider_top.append_child(&brand);
        }
        sider_top.append_child(&btn(
            if state.sider_collapsed { "»" } else { "«" },
            "ds-icon-btn",
            "toggle-sider",
        ));
        sider.append_child(&sider_top);

        if state.sider_collapsed {
            sider.append_child(&btn("+", "ds-icon-btn", "new-chat"));
            sider.append_child(&btn("⚙", "ds-icon-btn", "open-settings"));
        } else {
            sider.append_child(&btn(&format!("+  {}", s.new_chat), "ds-new-btn", "new-chat"));
            let group = el("div", "ds-group-label");
            group.set_text_content(s.today);
            sider.append_child(&group);

            let list = el("div", "ds-session-list");
            for session in &state.sessions {
                let row_class = if session.id == state.active_session_id {
                    "ds-session-row ds-session-active"
                } else {
                    "ds-session-row"
                };
                let row = el("div", row_class);
                let select_btn = btn(
                    &session.title,
                    "ds-session-title",
                    &format!("select-session:{}", session.id),
                );
                let del_btn = btn("×", "ds-session-del", &format!("delete-session:{}", session.id));
                row.append_child(&select_btn);
                row.append_child(&del_btn);
                list.append_child(&row);
            }
            sider.append_child(&list);

            let footer = el("div", "ds-sider-footer");
            footer.append_child(&btn(
                &format!("⚙ {}", s.settings),
                "ds-footer-btn",
                "open-settings",
            ));
            footer.append_child(&btn(
                if state.dark_theme {
                    s.theme_light
                } else {
                    s.theme_dark
                },
                "ds-footer-btn",
                "toggle-theme",
            ));
            footer.append_child(&btn(s.lang_label, "ds-footer-btn", "toggle-lang"));
            sider.append_child(&footer);
        }
        app.append_child(&sider);

        // --- Main Column ---
        let main = el("section", "ds-main");
        let header = el("header", "ds-header");
        let h_title = el("div", "ds-header-title");
        let session_title = state
            .active_session()
            .map(|sess| sess.title.as_str())
            .unwrap_or(s.new_chat);
        h_title.set_text_content(session_title);
        let h_meta = el("div", "ds-header-meta");
        h_meta.set_text_content(&format!("{} · wasm32-unknown-unknown", state.model));
        header.append_child(&h_title);
        header.append_child(&h_meta);
        main.append_child(&header);

        let scroll = el("div", "ds-scroll");
        let container = el("div", "ds-container");

        let pairs = state
            .active_session()
            .map(|sess| sess.pairs.as_slice())
            .unwrap_or(&[]);

        if pairs.is_empty() {
            let welcome = el("div", "ds-welcome");
            let wlogo = el("div", "ds-welcome-logo");
            wlogo.set_text_content("D");
            let h1 = el("h1", "");
            h1.set_text_content(s.welcome_title);
            let p = el("p", "");
            p.set_text_content(s.welcome_sub);
            welcome.append_child(&wlogo);
            welcome.append_child(&h1);
            welcome.append_child(&p);

            let grid = el("div", "ds-suggestions");
            for (idx, prompt) in s.suggestions.iter().enumerate() {
                grid.append_child(&btn(prompt, "ds-suggestion", &format!("suggest:{idx}")));
            }
            welcome.append_child(&grid);
            container.append_child(&welcome);
        } else {
            for (pair_idx, pair) in pairs.iter().enumerate() {
                // User turn
                let urow = el("div", "ds-msg-user-row");
                if let Some(ref url) = pair.user_image_url {
                    let img = el("img", "ds-attach-img");
                    img.set_attribute("src", url);
                    urow.append_child(&img);
                }
                if !pair.user_text.is_empty() {
                    let bubble = el("div", "ds-msg-user");
                    bubble.set_text_content(&pair.user_text);
                    urow.append_child(&bubble);
                }
                container.append_child(&urow);

                // Assistant turn
                if let Some(reply) = pair.replies.get(pair.active_reply) {
                    let arow = el("div", "ds-msg-assistant-row");
                    let avatar = el("div", "ds-avatar");
                    avatar.set_text_content("D");
                    let body_col = el("div", "ds-msg-body");

                    if let Some(ref thinking) = reply.thinking {
                        let tbox = el("div", "ds-thinking");
                        let arrow = if reply.thinking_open { "▾" } else { "▸" };
                        tbox.append_child(&btn(
                            &format!("{arrow} {}", s.thinking_done),
                            "ds-thinking-toggle",
                            &format!("toggle-think:{pair_idx}"),
                        ));
                        if reply.thinking_open {
                            let tbody = el("div", "ds-thinking-body");
                            tbody.set_text_content(thinking);
                            tbox.append_child(&tbody);
                        }
                        body_col.append_child(&tbox);
                    }

                    markdown::render_markdown_into(&body_col, &reply.content);

                    let actions = el("div", "ds-actions");
                    if pair.replies.len() > 1 {
                        actions.append_child(&btn(
                            "‹",
                            "ds-action-btn",
                            &format!("branch-prev:{pair_idx}"),
                        ));
                        let counter = el("span", "");
                        counter.set_text_content(&format!(
                            "{} / {}",
                            pair.active_reply + 1,
                            pair.replies.len()
                        ));
                        actions.append_child(&counter);
                        actions.append_child(&btn(
                            "›",
                            "ds-action-btn",
                            &format!("branch-next:{pair_idx}"),
                        ));
                    }
                    actions.append_child(&btn(
                        &format!("↻ {}", s.regenerate),
                        "ds-action-btn",
                        &format!("regen:{pair_idx}"),
                    ));
                    body_col.append_child(&actions);

                    arow.append_child(&avatar);
                    arow.append_child(&body_col);
                    container.append_child(&arow);
                }
            }
        }

        if state.loading {
            let arow = el("div", "ds-msg-assistant-row");
            let avatar = el("div", "ds-avatar");
            avatar.set_text_content("D");
            let status = el("div", "ds-thinking");
            status.set_text_content(s.thinking_title);
            arow.append_child(&avatar);
            arow.append_child(&status);
            container.append_child(&arow);
        }

        if let Some(ref err) = state.error {
            let ebox = el("div", "ds-error");
            let span = el("span", "");
            span.set_text_content(err);
            ebox.append_child(&span);
            ebox.append_child(&btn("×", "ds-action-btn", "dismiss-error"));
            container.append_child(&ebox);
        }

        let anchor = el("div", "");
        anchor.set_attribute("id", "ds-scroll-anchor");
        container.append_child(&anchor);
        scroll.append_child(&container);
        main.append_child(&scroll);

        // --- Composer ---
        let cwrap = el("div", "ds-composer-wrap");
        let composer = el("div", "ds-composer");

        if let Some(ref att) = state.attachment {
            let arow = el("div", "ds-actions");
            let img = el("img", "ds-attach-img");
            img.set_attribute("src", &att.data_url);
            let name = el("span", "");
            name.set_text_content(&att.name);
            arow.append_child(&img);
            arow.append_child(&name);
            arow.append_child(&btn("×", "ds-action-btn", "remove-attachment"));
            composer.append_child(&arow);
        }

        let textarea = el("textarea", "ds-textarea");
        textarea.set_attribute("id", "ds-composer-input");
        textarea.set_attribute("placeholder", s.placeholder);
        textarea.set_property("value", &state.draft);
        textarea.add_event_listener("input", "draft-input");
        textarea.add_event_listener("keydown", "composer-keydown");
        composer.append_child(&textarea);

        let toolbar = el("div", "ds-toolbar");
        toolbar.append_child(&btn(
            s.deep_think,
            if state.deep_think {
                "ds-pill ds-pill-active"
            } else {
                "ds-pill"
            },
            "toggle-think-mode",
        ));
        toolbar.append_child(&btn(
            s.web_search,
            if state.web_search {
                "ds-pill ds-pill-active"
            } else {
                "ds-pill"
            },
            "toggle-search-mode",
        ));

        let file_input = el("input", "");
        file_input.set_attribute("id", "ds-file-input");
        file_input.set_attribute("type", "file");
        file_input.set_attribute("accept", "image/*");
        file_input.add_event_listener("change", "attach-file");
        toolbar.append_child(&file_input);

        if state.loading {
            toolbar.append_child(&btn(s.stop, "ds-send-btn", "stop-gen"));
        } else {
            toolbar.append_child(&btn(s.send, "ds-send-btn", "send-now"));
        }
        composer.append_child(&toolbar);
        cwrap.append_child(&composer);
        main.append_child(&cwrap);
        app.append_child(&main);

        // --- Settings Modal ---
        if state.settings_open {
            let backdrop = el("div", "ds-modal-backdrop");
            let modal = el("div", "ds-modal");

            let head = el("div", "ds-modal-head");
            let title = el("span", "");
            title.set_text_content(s.api_settings);
            head.append_child(&title);
            head.append_child(&btn("×", "ds-icon-btn", "close-settings"));
            modal.append_child(&head);

            // Protocol toggle
            let f_proto = el("div", "ds-field");
            let l_proto = el("label", "");
            l_proto.set_text_content(s.protocol);
            f_proto.append_child(&l_proto);
            f_proto.append_child(&btn(
                state.protocol.label(),
                "ds-btn-secondary",
                "cycle-protocol",
            ));
            modal.append_child(&f_proto);

            // Base URL
            let f_base = el("div", "ds-field");
            let l_base = el("label", "");
            l_base.set_text_content(s.base_url);
            let i_base = el("input", "ds-input");
            i_base.set_attribute("id", "ds-setting-base");
            i_base.set_property("value", &state.base_url);
            f_base.append_child(&l_base);
            f_base.append_child(&i_base);
            modal.append_child(&f_base);

            // Model
            let f_model = el("div", "ds-field");
            let l_model = el("label", "");
            l_model.set_text_content(s.model);
            let i_model = el("input", "ds-input");
            i_model.set_attribute("id", "ds-setting-model");
            i_model.set_property("value", &state.model);
            f_model.append_child(&l_model);
            f_model.append_child(&i_model);
            modal.append_child(&f_model);

            // API Key
            let f_key = el("div", "ds-field");
            let l_key = el("label", "");
            l_key.set_text_content(s.api_key);
            let i_key = el("input", "ds-input");
            i_key.set_attribute("id", "ds-setting-key");
            i_key.set_attribute("type", "password");
            i_key.set_attribute("placeholder", "sk-…");
            i_key.set_property("value", &state.api_key);
            f_key.append_child(&l_key);
            f_key.append_child(&i_key);
            modal.append_child(&f_key);

            if let Some(ref st) = state.verify_status {
                let banner = match st {
                    Ok(msg) => {
                        let b = el("div", "ds-banner-ok");
                        b.set_text_content(msg);
                        b
                    },
                    Err(msg) => {
                        let b = el("div", "ds-error");
                        b.set_text_content(msg);
                        b
                    },
                };
                modal.append_child(&banner);
            }

            let actions = el("div", "ds-modal-actions");
            actions.append_child(&btn(s.clear_all, "ds-btn-danger", "clear-all"));
            let right = el("div", "ds-actions");
            right.append_child(&btn(s.verify_key, "ds-btn-secondary", "verify-key"));
            right.append_child(&btn(s.save, "ds-send-btn", "save-settings"));
            actions.append_child(&right);
            modal.append_child(&actions);

            backdrop.append_child(&modal);
            app.append_child(&backdrop);
        }

        root.append_child(&app);

        if let Ok(scroll_anchor) = document::get_element_by_id("ds-scroll-anchor") {
            scroll_anchor.scroll_into_view();
        }
    });
}

fn read_input(id: &str) -> Option<String> {
    document::get_element_by_id(id)
        .ok()
        .map(|e| e.get_property("value"))
}

fn save_settings_from_dom(state: &mut AppState) {
    if let Some(v) = read_input("ds-setting-base") {
        if !v.trim().is_empty() {
            state.base_url = v.trim().to_string();
        }
    }
    if let Some(v) = read_input("ds-setting-model") {
        if !v.trim().is_empty() {
            state.model = v.trim().to_string();
        }
    }
    if let Some(v) = read_input("ds-setting-key") {
        state.api_key = v.trim().to_string();
    }
}

struct Component;

impl Guest for Component {
    fn run() {
        console::log("[deepseek-chat.wasm] run()");
        APP.with(|slot| *slot.borrow_mut() = Some(AppState::new()));
        render();
    }

    fn on_event(event: EventData) {
        let mut needs_render = true;
        APP.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return;
            };

            let id = event.handler_id.as_str();
            match id {
                "draft-input" => {
                    state.draft = event.value;
                    needs_render = false;
                },
                "composer-keydown" => {
                    if event.key == "Enter" && !event.shift {
                        let text = read_input("ds-composer-input")
                            .unwrap_or_else(|| state.draft.clone());
                        state.send_prompt(text);
                    } else {
                        needs_render = false;
                    }
                },
                "send-now" => {
                    let text = read_input("ds-composer-input")
                        .unwrap_or_else(|| state.draft.clone());
                    state.send_prompt(text);
                },
                "stop-gen" => {
                    if let Some(req_id) = state.active_request_id.take() {
                        state.pending.remove(&req_id);
                    }
                    state.loading = false;
                },
                "new-chat" => state.create_new_session(),
                "toggle-sider" => state.sider_collapsed = !state.sider_collapsed,
                "toggle-theme" => state.dark_theme = !state.dark_theme,
                "toggle-lang" => {
                    state.lang = match state.lang {
                        Lang::En => Lang::Zh,
                        Lang::Zh => Lang::En,
                    };
                },
                "toggle-think-mode" => state.deep_think = !state.deep_think,
                "toggle-search-mode" => state.web_search = !state.web_search,
                "open-settings" => {
                    state.settings_open = true;
                    state.verify_status = None;
                },
                "close-settings" => state.settings_open = false,
                "cycle-protocol" => {
                    save_settings_from_dom(state);
                    state.protocol = state.protocol.next();
                    match state.protocol {
                        ApiProtocol::DeepSeekOpenAi => {
                            state.base_url = "https://api.deepseek.com".to_string();
                            state.model = "deepseek-chat".to_string();
                        },
                        ApiProtocol::DeepSeekAnthropic => {
                            state.base_url = "https://api.deepseek.com".to_string();
                            state.model = "deepseek-chat".to_string();
                        },
                        ApiProtocol::Ollama => {
                            state.base_url = "http://127.0.0.1:11434".to_string();
                            state.model = "qwen3.5-27b-q4:latest".to_string();
                        },
                    }
                },
                "save-settings" => {
                    save_settings_from_dom(state);
                    state.settings_open = false;
                    state.error = None;
                },
                "verify-key" => {
                    save_settings_from_dom(state);
                    state.verify_key();
                },
                "clear-all" => {
                    state.sessions.clear();
                    state.create_new_session();
                    state.settings_open = false;
                },
                "dismiss-error" => state.error = None,
                "remove-attachment" => state.attachment = None,
                "attach-file" => {
                    if let Ok(input) = document::get_element_by_id("ds-file-input") {
                        if input.file_count() > 0 {
                            let name = input.file_name(0);
                            let mime = {
                                let m = input.file_type(0);
                                if m.is_empty() {
                                    "image/png".to_string()
                                } else {
                                    m
                                }
                            };
                            if let Ok(bytes) = input.file_bytes(0) {
                                if bytes.len() <= MAX_ATTACHMENT_BYTES {
                                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                                    let data_url = format!("data:{mime};base64,{b64}");
                                    state.attachment = Some(Attachment {
                                        name,
                                        mime,
                                        base64: b64,
                                        data_url,
                                    });
                                } else {
                                    state.error = Some("Attachment exceeds 8 MiB limit.".to_string());
                                }
                            }
                            input.clear_files();
                        }
                    }
                },
                _ => {
                    if let Some(rest) = id.strip_prefix("select-session:") {
                        if let Ok(sid) = rest.parse::<u32>() {
                            state.active_session_id = sid;
                            state.error = None;
                        }
                    } else if let Some(rest) = id.strip_prefix("delete-session:") {
                        if let Ok(sid) = rest.parse::<u32>() {
                            state.delete_session(sid);
                        }
                    } else if let Some(rest) = id.strip_prefix("suggest:") {
                        if let Ok(idx) = rest.parse::<usize>() {
                            let prompt = i18n::t(state.lang)
                                .suggestions
                                .get(idx)
                                .copied()
                                .unwrap_or_default()
                                .to_string();
                            state.send_prompt(prompt);
                        }
                    } else if let Some(rest) = id.strip_prefix("toggle-think:") {
                        if let Ok(idx) = rest.parse::<usize>() {
                            if let Some(session) = state.active_session_mut() {
                                if let Some(pair) = session.pairs.get_mut(idx) {
                                    if let Some(reply) = pair.replies.get_mut(pair.active_reply) {
                                        reply.thinking_open = !reply.thinking_open;
                                    }
                                }
                            }
                        }
                    } else if let Some(rest) = id.strip_prefix("regen:") {
                        if let Ok(idx) = rest.parse::<usize>() {
                            state.regenerate_pair(idx);
                        }
                    } else if let Some(rest) = id.strip_prefix("branch-prev:") {
                        if let Ok(idx) = rest.parse::<usize>() {
                            if let Some(session) = state.active_session_mut() {
                                if let Some(pair) = session.pairs.get_mut(idx) {
                                    if pair.active_reply > 0 {
                                        pair.active_reply -= 1;
                                    }
                                }
                            }
                        }
                    } else if let Some(rest) = id.strip_prefix("branch-next:") {
                        if let Ok(idx) = rest.parse::<usize>() {
                            if let Some(session) = state.active_session_mut() {
                                if let Some(pair) = session.pairs.get_mut(idx) {
                                    if pair.active_reply + 1 < pair.replies.len() {
                                        pair.active_reply += 1;
                                    }
                                }
                            }
                        }
                    } else {
                        needs_render = false;
                    }
                },
            }
        });
        if needs_render {
            render();
        }
    }

    fn on_fetch(
        request_id: u32,
        ok: bool,
        status: u16,
        body: Vec<u8>,
        error: Option<String>,
    ) {
        APP.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return;
            };
            let Some(pending) = state.pending.remove(&request_id) else {
                return;
            };

            match pending {
                PendingRequest::VerifyKey => {
                    if !ok {
                        state.verify_status = Some(Err(
                            error.unwrap_or_else(|| "Network error".to_string()),
                        ));
                    } else if status == 200 {
                        state.verify_status = Some(Ok("✓ API connection verified".to_string()));
                    } else {
                        state.verify_status = Some(Err(format!("HTTP {status}")));
                    }
                },
                PendingRequest::Chat {
                    session_id,
                    pair_index,
                    protocol,
                } => {
                    if state.active_request_id == Some(request_id) {
                        state.active_request_id = None;
                    }
                    state.loading = false;

                    if !ok {
                        state.error =
                            Some(error.unwrap_or_else(|| "Network request failed".to_string()));
                        return;
                    }
                    if status != 200 {
                        let snippet = String::from_utf8_lossy(&body);
                        state.error = Some(format!(
                            "HTTP {status}: {}",
                            snippet.chars().take(240).collect::<String>()
                        ));
                        return;
                    }

                    match parse_chat_response(protocol, &body) {
                        Ok(reply) => {
                            if let Some(session) =
                                state.sessions.iter_mut().find(|s| s.id == session_id)
                            {
                                if let Some(pair) = session.pairs.get_mut(pair_index) {
                                    pair.replies.push(AssistantVariant {
                                        thinking: reply.thinking,
                                        content: reply.content,
                                        thinking_open: true,
                                    });
                                    pair.active_reply = pair.replies.len() - 1;
                                }
                            }
                        },
                        Err(e) => {
                            state.error = Some(e);
                        },
                    }
                },
            }
        });
        render();
    }
}

export!(Component);
