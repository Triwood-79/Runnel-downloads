import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import CaptureTopic, { type CaptureTopicChoice } from "../components/CaptureTopic";
import DeleteConfirm from "../components/DeleteConfirm";
import { getSnapshot, type Source, type QuickContext } from "../lib/api";
import { sourceTitle } from "../lib/sourceTitle";

export default function QuickNote() {
  const { t, i18n } = useTranslation();
  const [generation, setGeneration] = useState(0);
  const [context, setContext] = useState<QuickContext>();
  const [source, setSource] = useState<Source>();
  const [topic, setTopic] = useState<CaptureTopicChoice>();
  const [text, setText] = useState("");
  const [page, setPage] = useState("");
  const [section, setSection] = useState("");
  const [related, setRelated] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const saving = useRef(false);
  const input = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    let disposed = false;
    let off: (() => void) | undefined;
    let request = 0;
    const load = async () => {
      const id = ++request;
      try {
        const [ctx, snapshot] = await Promise.all([invoke<QuickContext>("get_quick_context"), getSnapshot()]);
        if (disposed || id !== request) return;

        setGeneration(value => value + 1);
        setContext(ctx);
        const savedSource = ctx.item?.source ?? ctx.source;
        setSource({ ...savedSource, title: sourceTitle(savedSource) });
        setTopic(undefined);
        setText(ctx.item?.note ?? "");
        setPage(ctx.item?.source.page ?? "");
        setSection(ctx.item?.source.section ?? "");
        setRelated(false);
        setError("");
        void i18n.changeLanguage(snapshot.settings.language === "system" ? snapshot.systemLanguage : snapshot.settings.language);
        document.documentElement.dataset.theme = snapshot.settings.theme === "system"
          ? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light")
          : snapshot.settings.theme;
      } catch {
        if (!disposed && id === request) setError("common.error");
      }
    };
    void load();
    void listen("quicknote-opened", () => void load()).then(unlisten => {
      if (disposed) unlisten();
      else off = unlisten;
    });
    return () => { disposed = true; off?.(); };
  }, [i18n]);

  useEffect(() => {
    input.current?.focus({ preventScroll: true });
  }, [generation]);

  const cannotSave = !context || (!context.item && !text.trim()) || (topic?.creating && !topic.name.trim());
  const dismiss = () => {
    if (!saving.current) void invoke("dismiss_quick_note").catch(() => setError("common.error"));
  };
  const save = async () => {
    if (saving.current || cannotSave) return;
    saving.current = true;
    setBusy(true);
    setError("");
    try {
      await invoke("save_quick_note", {
        text, page, section, relate: related, source,
        captureTopic: topic?.name.trim(), createCaptureTopic: topic?.creating,
      });
    } catch (cause) {
      setError(cause === "topic_unavailable" ? "topics.unavailable" : "common.error");
    } finally {
      saving.current = false;
      setBusy(false);
    }
  };

  return <main className="quick-note" aria-busy={busy} onKeyDown={event => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "Escape") {
      event.preventDefault();
      dismiss();
    } else if (event.key === "Enter" && !event.shiftKey && event.target === input.current) {
      event.preventDefault();
      void save();
    }
  }}>
    <h1>{t(context?.item ? "capture.addNote" : "capture.thought")}</h1>
    <div className="quick-note-fields">
      <textarea ref={input} aria-label={t("capture.noteInput")} value={text}
        onChange={event => setText(event.target.value)} rows={3} disabled={busy || !context}
        placeholder={t("capture.notePlaceholder")} />
      {context && <CaptureTopic key={generation} suggested={context.topic ?? context.item?.topic ?? ""}
        disabled={busy} choice={topic} onChange={setTopic} />}
      {source && <details className="quick-source" key={"source-" + generation}>
        <summary>
          <span>{t("capture.editSource")}</span>
          <span className="quick-source-preview" title={source.title || source.app}>
            {sourceTitle(source) || source.app || t("capture.noSource")}
          </span>
        </summary>
        <div className="quick-source-fields">
          {(["title", "url", "file"] as const).map(key => <label key={key}>
            <span>{t("capture.source." + key)}</span>
            <input value={source[key]} disabled={busy} onChange={event => setSource({ ...source, [key]: event.target.value })} />
          </label>)}
        </div>
      </details>}
      {context?.item && <details><summary>{t("capture.excerpt")}</summary>
        <pre>{context.item.contentText || t("capture.imageSaved")}</pre>
      </details>}
      {context?.item && <div className="quick-locations">
        <input aria-label={t("capture.page")} value={page} disabled={busy} onChange={event => setPage(event.target.value)} placeholder={t("capture.page")} />
        <input aria-label={t("capture.section")} value={section} disabled={busy} onChange={event => setSection(event.target.value)} placeholder={t("capture.section")} />
      </div>}
      {!context?.item && context?.previousId && <label className="quick-related">
        <input type="checkbox" checked={related} disabled={busy} onChange={event => setRelated(event.target.checked)} />
        {t("capture.relatePrevious")}
      </label>}
      {error && <p role="alert">{t(error)}</p>}
    </div>
    <footer>
      {context?.item && <DeleteConfirm key={context.item.id + generation} disabled={busy} label={t("capture.discard")}
        onConfirm={async () => { try { await invoke("discard_quick_note"); } catch (error) { setError("common.error"); throw error; } }} />}
      <button disabled={busy} onClick={() => void invoke("attach_capture_files").catch(() => setError("common.error"))}>{t("capture.attach")}</button>
      <button disabled={busy} onClick={dismiss}>{t("capture.keepWithoutNote")}</button>
      <button className="primary" disabled={busy || cannotSave} onClick={() => void save()}>{t("common.save")}</button>
    </footer>
    <small>{t("capture.noteKeys")}</small>
  </main>;
}
