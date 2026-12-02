//! DeepSeek Chat theme & layout stylesheet (ported from `deepseek-ai/chat-demo`'s
//! `theme.css`, `App.module.css`, `Sider.module.css`, `ChatInput.module.css`, and
//! `markdown.css`), injected directly by the Wasm component with zero JS.

pub const STYLESHEET: &str = r#"
:root {
  --ds-font: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Noto Sans", "PingFang SC", sans-serif;
  --ds-mono: Menlo, Monaco, Consolas, "JetBrains Mono", "Fira Code", monospace;
  --ds-blue: #3964fe;
  --ds-blue-hover: #2852ec;
  --ds-blue-soft: #edf3fe;
  --ds-blue-border: #b7c8fe;
  --ds-bg: #ffffff;
  --ds-sider: #f9fafb;
  --ds-surface: #f5f6f7;
  --ds-surface-hover: #ebEEF2;
  --ds-user-bubble: #edf3fe;
  --ds-border: #e1e5ee;
  --ds-text: #0f1115;
  --ds-text-muted: #61666b;
  --ds-text-subtle: #81858c;
  --ds-code-bg: #f4f6fa;
  --ds-danger: #dc2626;
  --ds-ok: #16a34a;
  --ds-shadow: 0 4px 20px rgba(15, 17, 21, 0.08);
}

body[data-ds-dark-theme="true"] {
  --ds-blue: #5686fe;
  --ds-blue-hover: #679efe;
  --ds-blue-soft: #283142;
  --ds-blue-border: #34415b;
  --ds-bg: #1b1b1c;
  --ds-sider: #151517;
  --ds-surface: #252629;
  --ds-surface-hover: #2f3136;
  --ds-user-bubble: #283142;
  --ds-border: #353638;
  --ds-text: #f1f3f5;
  --ds-text-muted: #adb2b8;
  --ds-text-subtle: #81858c;
  --ds-code-bg: #121316;
  --ds-danger: #f25a5a;
  --ds-ok: #4ed17e;
  --ds-shadow: 0 8px 30px rgba(0, 0, 0, 0.45);
}

*, *::before, *::after { box-sizing: border-box; }
html, body { height: 100%; margin: 0; padding: 0; }
body {
  font-family: var(--ds-font);
  font-size: 14px;
  line-height: 1.6;
  background: var(--ds-bg);
  color: var(--ds-text);
  overflow: hidden;
}

button, input, textarea, select {
  font-family: inherit;
  color: inherit;
}
button { cursor: pointer; border: none; background: transparent; }

.ds-app {
  display: flex;
  height: 100vh;
  width: 100vw;
  overflow: hidden;
  background: var(--ds-bg);
}

/* Sidebar */
.ds-sider {
  width: 260px;
  flex-shrink: 0;
  background: var(--ds-sider);
  border-right: 1px solid var(--ds-border);
  display: flex;
  flex-direction: column;
  padding: 14px 12px;
  gap: 12px;
}
.ds-sider-collapsed {
  width: 56px;
  align-items: center;
  padding: 14px 8px;
}
.ds-sider-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.ds-brand {
  display: flex;
  align-items: center;
  gap: 8px;
  font-weight: 700;
  font-size: 17px;
  letter-spacing: -0.02em;
}
.ds-logo {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--ds-blue);
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
  font-weight: 800;
  font-size: 15px;
}
.ds-icon-btn {
  width: 32px;
  height: 32px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--ds-text-muted);
  font-size: 15px;
}
.ds-icon-btn:hover { background: var(--ds-surface-hover); color: var(--ds-text); }

.ds-new-btn {
  width: 100%;
  height: 38px;
  border-radius: 12px;
  background: var(--ds-blue-soft);
  border: 1px solid var(--ds-blue-border);
  color: var(--ds-blue);
  font-weight: 600;
  font-size: 13px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
}
.ds-new-btn:hover { filter: brightness(0.97); }

.ds-group-label {
  font-size: 11px;
  font-weight: 600;
  color: var(--ds-text-subtle);
  padding: 4px 8px 2px;
}
.ds-session-list {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.ds-session-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 8px 10px;
  border-radius: 10px;
  font-size: 13px;
  color: var(--ds-text);
}
.ds-session-row:hover { background: var(--ds-surface-hover); }
.ds-session-active { background: var(--ds-blue-soft); color: var(--ds-blue); font-weight: 600; }
.ds-session-title {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: left;
}
.ds-session-del {
  font-size: 13px;
  color: var(--ds-text-subtle);
  padding: 2px 6px;
  border-radius: 6px;
}
.ds-session-del:hover { color: var(--ds-danger); background: var(--ds-surface); }

.ds-sider-footer {
  border-top: 1px solid var(--ds-border);
  padding-top: 10px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.ds-footer-btn {
  padding: 6px 10px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 500;
  color: var(--ds-text-muted);
  border: 1px solid var(--ds-border);
}
.ds-footer-btn:hover { background: var(--ds-surface-hover); color: var(--ds-text); }

/* Main column */
.ds-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  height: 100vh;
}
.ds-header {
  height: 52px;
  flex-shrink: 0;
  border-bottom: 1px solid var(--ds-border);
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 20px;
}
.ds-header-title { font-weight: 600; font-size: 14px; }
.ds-header-meta { font-size: 12px; color: var(--ds-text-subtle); font-family: var(--ds-mono); }

.ds-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 24px 20px;
}
.ds-container {
  max-width: 780px;
  margin: 0 auto;
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 20px;
}

/* Welcome */
.ds-welcome {
  margin: 56px auto 12px;
  text-align: center;
  max-width: 640px;
}
.ds-welcome-logo {
  width: 52px;
  height: 52px;
  border-radius: 16px;
  background: var(--ds-blue);
  color: #fff;
  font-size: 26px;
  font-weight: 800;
  display: flex;
  align-items: center;
  justify-content: center;
  margin: 0 auto 14px;
  box-shadow: var(--ds-shadow);
}
.ds-welcome h1 { margin: 0 0 6px; font-size: 26px; font-weight: 700; letter-spacing: -0.02em; }
.ds-welcome p { margin: 0 0 22px; color: var(--ds-text-muted); font-size: 13px; }
.ds-suggestions {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
  text-align: left;
}
.ds-suggestion {
  padding: 12px 14px;
  border-radius: 12px;
  border: 1px solid var(--ds-border);
  background: var(--ds-surface);
  font-size: 13px;
  line-height: 1.45;
  color: var(--ds-text);
  text-align: left;
}
.ds-suggestion:hover { border-color: var(--ds-blue); background: var(--ds-blue-soft); }

/* Messages */
.ds-msg-user-row {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 6px;
}
.ds-msg-user {
  max-width: 82%;
  padding: 10px 16px;
  border-radius: 18px;
  background: var(--ds-user-bubble);
  color: var(--ds-text);
  white-space: pre-wrap;
  word-break: break-word;
}
.ds-msg-assistant-row {
  display: flex;
  gap: 12px;
  align-items: flex-start;
}
.ds-avatar {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--ds-blue);
  color: #fff;
  font-weight: 800;
  font-size: 13px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  margin-top: 2px;
}
.ds-msg-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

/* Thinking block */
.ds-thinking {
  border-left: 2px solid var(--ds-border);
  padding: 4px 12px;
  color: var(--ds-text-muted);
  font-size: 13px;
}
.ds-thinking-toggle {
  font-size: 12px;
  font-weight: 600;
  color: var(--ds-text-subtle);
  padding: 2px 0;
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.ds-thinking-body {
  margin-top: 6px;
  white-space: pre-wrap;
  word-break: break-word;
  font-size: 13px;
  color: var(--ds-text-muted);
}

/* Markdown prose */
.ds-md p { margin: 0 0 10px; }
.ds-md p:last-child { margin-bottom: 0; }
.ds-md h1, .ds-md h2, .ds-md h3 { margin: 14px 0 8px; font-weight: 700; line-height: 1.3; }
.ds-md h1 { font-size: 20px; }
.ds-md h2 { font-size: 17px; }
.ds-md h3 { font-size: 15px; }
.ds-md ul, .ds-md ol { margin: 0 0 10px; padding-left: 22px; }
.ds-md li { margin-bottom: 4px; }
.ds-md blockquote {
  margin: 8px 0;
  padding: 4px 12px;
  border-left: 3px solid var(--ds-blue);
  color: var(--ds-text-muted);
}
.ds-md code {
  font-family: var(--ds-mono);
  font-size: 12.5px;
  background: var(--ds-code-bg);
  padding: 2px 5px;
  border-radius: 5px;
}
.ds-codeblock {
  margin: 10px 0;
  border-radius: 10px;
  border: 1px solid var(--ds-border);
  background: var(--ds-code-bg);
  overflow: hidden;
}
.ds-codeblock-head {
  padding: 6px 12px;
  font-size: 11px;
  font-family: var(--ds-mono);
  color: var(--ds-text-subtle);
  border-bottom: 1px solid var(--ds-border);
  display: flex;
  justify-content: space-between;
}
.ds-codeblock pre {
  margin: 0;
  padding: 12px;
  overflow-x: auto;
  font-family: var(--ds-mono);
  font-size: 12.5px;
  line-height: 1.5;
  white-space: pre;
}
.ds-md a { color: var(--ds-blue); text-decoration: underline; }
.ds-md hr { border: none; border-top: 1px solid var(--ds-border); margin: 12px 0; }

/* Message actions & branch switcher */
.ds-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--ds-text-subtle);
}
.ds-action-btn {
  padding: 3px 8px;
  border-radius: 6px;
  font-size: 12px;
  color: var(--ds-text-muted);
}
.ds-action-btn:hover { background: var(--ds-surface-hover); color: var(--ds-text); }

/* Composer */
.ds-composer-wrap {
  padding: 12px 20px 20px;
  flex-shrink: 0;
}
.ds-composer {
  max-width: 780px;
  margin: 0 auto;
  border-radius: 20px;
  border: 1px solid var(--ds-border);
  background: var(--ds-surface);
  padding: 12px 14px;
  box-shadow: var(--ds-shadow);
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.ds-composer:focus-within { border-color: var(--ds-blue); }
.ds-textarea {
  width: 100%;
  min-height: 44px;
  max-height: 180px;
  border: none;
  outline: none;
  resize: none;
  background: transparent;
  font-size: 14px;
  line-height: 1.5;
}
.ds-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.ds-pill {
  padding: 5px 12px;
  border-radius: 999px;
  border: 1px solid var(--ds-border);
  background: var(--ds-bg);
  font-size: 12px;
  font-weight: 500;
  color: var(--ds-text-muted);
}
.ds-pill-active {
  background: var(--ds-blue-soft);
  border-color: var(--ds-blue-border);
  color: var(--ds-blue);
  font-weight: 600;
}
.ds-send-btn {
  margin-left: auto;
  padding: 7px 16px;
  border-radius: 999px;
  background: var(--ds-blue);
  color: #fff;
  font-size: 13px;
  font-weight: 600;
}
.ds-send-btn:hover { background: var(--ds-blue-hover); }
.ds-send-btn:disabled { opacity: 0.5; cursor: not-allowed; }

.ds-error {
  padding: 10px 14px;
  border-radius: 10px;
  border: 1px solid var(--ds-danger);
  color: var(--ds-danger);
  font-size: 12.5px;
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.ds-banner-ok {
  padding: 8px 12px;
  border-radius: 8px;
  border: 1px solid var(--ds-ok);
  color: var(--ds-ok);
  font-size: 12px;
}

/* Modal */
.ds-modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.5);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 100;
}
.ds-modal {
  width: 460px;
  max-width: 92vw;
  background: var(--ds-bg);
  border: 1px solid var(--ds-border);
  border-radius: 16px;
  padding: 20px;
  box-shadow: var(--ds-shadow);
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.ds-modal-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-weight: 700;
  font-size: 16px;
}
.ds-field { display: flex; flex-direction: column; gap: 5px; }
.ds-field label { font-size: 12px; font-weight: 600; color: var(--ds-text-muted); }
.ds-input {
  width: 100%;
  padding: 8px 10px;
  border-radius: 10px;
  border: 1px solid var(--ds-border);
  background: var(--ds-surface);
  font-size: 13px;
  outline: none;
}
.ds-input:focus { border-color: var(--ds-blue); }
.ds-modal-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-top: 6px;
}
.ds-btn-secondary {
  padding: 7px 12px;
  border-radius: 10px;
  border: 1px solid var(--ds-border);
  background: var(--ds-surface);
  font-size: 12.5px;
  font-weight: 500;
}
.ds-btn-danger {
  padding: 7px 12px;
  border-radius: 10px;
  border: 1px solid var(--ds-danger);
  color: var(--ds-danger);
  font-size: 12.5px;
  font-weight: 500;
}
.ds-attach-img {
  max-width: 240px;
  max-height: 180px;
  border-radius: 10px;
  border: 1px solid var(--ds-border);
}
"#;
