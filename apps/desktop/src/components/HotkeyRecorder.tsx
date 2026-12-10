import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";

// Preserve focus/blur order across fields, including in-flight lease renewals.
let recordingCommands: Promise<unknown> = Promise.resolve();
function setRecording(token: string, active: boolean) {
  const next = recordingCommands.catch(() => {}).then(() =>
    invoke("set_hotkey_recording", { token, active }));
  recordingCommands = next;
  return next;
}

export default function HotkeyRecorder({ label, value, savedValue, onChange, onSave, disabled }: {
  label: string; value: string; savedValue: string; onChange: (value: string) => void; onSave: () => Promise<boolean>; disabled: boolean;
}) {
  const { t } = useTranslation();
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  const session = useRef<string | undefined>(undefined);
  const original = useRef(value);
  const timer = useRef<ReturnType<typeof setInterval> | undefined>(undefined);
  const [state, setState] = useState<"idle" | "starting" | "ready" | "error">("idle");
  const [invalid, setInvalid] = useState(false);
  const [feedback, setFeedback] = useState<"none" | "saved" | "failed">("none");
  const dirty = value !== savedValue;
  useEffect(() => { setFeedback("none"); }, [value]);
  async function confirm() {
    setFeedback(await onSave() ? "saved" : "failed");
  }
  function release() {
    const token = session.current;
    session.current = undefined;
    clearInterval(timer.current);
    if (token) void setRecording(token, false).catch(() => {});
    setState("idle");
    setInvalid(false);
  }
  useEffect(() => {
    const blur = () => input.current?.blur();
    window.addEventListener("blur", blur);
    window.addEventListener("pagehide", blur);
    return () => {
      window.removeEventListener("blur", blur);
      window.removeEventListener("pagehide", blur);
      clearInterval(timer.current);
      const token = session.current;
      session.current = undefined;
      if (token) void setRecording(token, false).catch(() => {});
    };
  }, []);
  async function begin() {
    const token = crypto.randomUUID();
    session.current = token;
    original.current = value;
    setInvalid(false);
    setState("starting");
    try {
      await setRecording(token, true);
      if (session.current !== token) return;
      setState("ready");
      timer.current = setInterval(() => {
        void setRecording(token, true).catch(() => {
          if (session.current === token) {
            release();
            setState("error");
          }
        });
      }, 2000);
    } catch {
      if (session.current === token) {
        release();
        setState("error");
      }
    }
  }
  function record(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Tab") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      onChange(original.current);
      event.currentTarget.blur();
      return;
    }
    if (state !== "ready" || event.repeat || event.nativeEvent.isComposing) return;
    if (event.key === "Backspace" || event.key === "Delete") {
      onChange("");
      setInvalid(false);
      return;
    }
    if (["Alt", "Control", "Shift", "Meta"].includes(event.key)) return;
    // WebView2 can omit code for Windows-injected keys. Its virtual key still
    // identifies the base key, including shifted digits and the grave key.
    const virtualKey = event.nativeEvent.keyCode;
    const fallback = !event.code || event.code === "Unidentified"
      ? ((virtualKey >= 65 && virtualKey <= 90) || (virtualKey >= 48 && virtualKey <= 57)
        ? String.fromCharCode(virtualKey) : virtualKey === 192 ? "~" : "") : "";
    const key = /^Key[A-Z]$/.test(event.code) ? event.code.slice(3)
      : /^Digit[0-9]$/.test(event.code) ? event.code.slice(5)
      : event.code === "Backquote" ? "~" : fallback;
    if (!key || event.metaKey || !(event.altKey || event.ctrlKey || event.shiftKey)) {
      setInvalid(true);
      return;
    }
    onChange([event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key].filter(Boolean).join("+"));
    setInvalid(false);
  }
  const message = invalid ? "recordUnsupported" : state === "error" ? "recordError"
    : state === "starting" ? "recordStarting" : feedback === "failed" ? "shortcutSaveFailed"
    : dirty ? "shortcutPending" : feedback === "saved" ? "shortcutSaved"
    : state === "ready" ? "recordReady" : "recordHint";
  return <div className="hotkey-recorder-row">
    <div className="setting-row hotkey-setting">
      <label htmlFor={id}>{label}</label>
      <div className="hotkey-controls">
        <input ref={input} id={id} aria-label={label} aria-describedby={id + "-hint"}
          className={(state === "ready" ? "is-recording " : "") + (dirty ? "has-changes" : "")} value={value} readOnly
          disabled={disabled} placeholder={t("guide.noShortcut")}
          onFocus={() => void begin()} onBlur={release} onKeyDown={record}/>
        <button type="button" className="hotkey-clear" disabled={disabled || !value}
          aria-label={t("capture.clearShortcut", { action: label })}
          onClick={() => onChange("")}>{t("capture.clear")}</button>
        <button type="button" className="primary hotkey-save" disabled={disabled || !dirty}
          aria-label={t("capture.saveShortcut", { action: label })}
          onClick={() => void confirm()}>{t("common.save")}</button>
      </div>
    </div>
    <p id={id + "-hint"} className={"hotkey-hint" + (state === "idle" && !invalid && !dirty && feedback === "none" ? " hotkey-hint-idle" : "") + (invalid || state === "error" || feedback === "failed" ? " hotkey-error" : "")}
      role={invalid || state === "error" || feedback === "failed" ? "alert" : "status"}>{t("capture." + message)}</p>
  </div>;
}
