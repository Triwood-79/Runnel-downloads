import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { useCaptureTopics } from "../lib/useCaptureTopics";
import { CaptureTopicOptions, topicOptionName, topicOptionValue } from "./CaptureTopic";

type TopicChange =
  | { action: "select" | "create" | "delete"; name: string }
  | { action: "rename"; name: string; replacement: string };

type View = { mode: "manage" | "create" } | { mode: "rename" | "delete"; name: string };

export default function CurrentTopic({ value, busy, onChanged, editRequested, onEditStarted }: {
  value: string;
  busy: boolean;
  onChanged: () => Promise<void>;
  editRequested: boolean;
  onEditStarted: () => void;
}) {
  const { t } = useTranslation();
  const { names, failed: loadFailed, reload } = useCaptureTopics();
  const [view, setView] = useState<View>();
  const [draft, setDraft] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const select = useRef<HTMLSelectElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const working = useRef(false);
  const manage = { mode: "manage" } as const;
  const disabled = busy || saving;
  const topics = [...new Set([value, ...(names ?? [])])].filter(Boolean);

  useEffect(() => {
    if (!editRequested) return;
    select.current?.focus();
    onEditStarted();
  }, [editRequested, onEditStarted]);

  useEffect(() => {
    const modal = dialog.current;
    if (!modal) return;
    if (view) {
      if (!modal.open) modal.showModal();
      modal.querySelector<HTMLElement>("[data-topic-focus]")?.focus();
    } else if (modal.open) {
      modal.close();
      select.current?.focus({ preventScroll: true });
    }
  }, [view]);

  function open(next?: View) {
    if (working.current) return;
    setError("");
    setDraft(next?.mode === "rename" ? next.name : "");
    setView(next);
  }

  async function apply(change: TopicChange) {
    if (disabled || working.current) return;
    working.current = true;
    setSaving(true);
    setError("");
    try {
      await invoke("manage_capture_topic", { change });
      reload();
      await onChanged();
      setView(change.action === "rename" || change.action === "delete" ? manage : undefined);
    } catch (cause) {
      setError(cause === "topic_exists" ? "topics.exists" :
        cause === "topic_unavailable" ? "topics.unavailable" : "inbox.topicSaveFailed");
    } finally {
      working.current = false;
      setSaving(false);
    }
  }

  const manageList = view?.mode === "manage";
  const editingName = view?.mode === "create" || view?.mode === "rename";
  const trimmed = draft.trim();

  return <>
    <label className="topic-chip" title={t("inbox.topicHelp")}>
      <span>{t("inbox.topic")}</span>
      <select ref={select} value={topicOptionValue(value)} disabled={disabled} onChange={event => {
        const choice = event.target.value;
        if (choice === "new") open({ mode: "create" });
        else if (choice === "manage") open(manage);
        else void apply({ action: "select", name: topicOptionName(choice) });
      }}>
        <CaptureTopicOptions topics={topics} manage />
      </select>
      {error && !view && <span className="topic-save-error" role="alert">{t(error)}</span>}
    </label>
    <dialog ref={dialog} className="topic-manager" aria-labelledby="topic-manager-title" onCancel={event => {
      event.preventDefault();
      if (!working.current) open();
    }}>
      {view && <>
        <h2 id="topic-manager-title">{t(view.mode === "manage" ? "topics.manage" : view.mode === "create" ?
          "topics.create" : view.mode === "rename" ? "topics.rename" : "topics.deleteTitle")}</h2>
        {manageList && <>
          {loadFailed && <p role="status">{t("capture.topicsUnavailable")} <button type="button" onClick={reload}>{t("common.retry")}</button></p>}
          {topics.length > 0 ? <ul className="topic-manager-list">
            {topics.map(name => <li key={name}>
              <span className="topic-manager-name" title={name}>{name}</span>
              <button type="button" disabled={disabled} aria-label={t("topics.renameNamed", { name })}
                onClick={() => open({ mode: "rename", name })}>{t("topics.rename")}</button>
              <button type="button" disabled={disabled} className="danger-action" aria-label={t("topics.deleteNamed", { name })}
                onClick={() => open({ mode: "delete", name })}>{t("topics.delete")}</button>
            </li>)}
          </ul> : names && <p className="topic-manager-help">{t("topics.empty")}</p>}
          <footer>
            <button type="button" disabled={disabled} onClick={() => open({ mode: "create" })}>{t("topics.create")}</button>
            <button type="button" data-topic-focus disabled={disabled} onClick={() => open()}>{t("capture.keepWithoutNote")}</button>
          </footer>
        </>}
        {editingName && <form onSubmit={event => {
          event.preventDefault();
          if (!trimmed || view.mode === "rename" && trimmed === view.name) return;
          void apply(view.mode === "rename" ?
            { action: "rename", name: view.name, replacement: trimmed } : { action: "create", name: trimmed });
        }}>
          <label className="topic-manager-form">
            <span>{t("capture.topicName")}</span>
            <input value={draft} maxLength={120} disabled={disabled} data-topic-focus
              onChange={event => { setDraft(event.target.value); setError(""); }}
              onKeyDown={event => { if (event.key === "Enter" && event.nativeEvent.isComposing) event.preventDefault(); }}
            />
          </label>
          <footer>
            <button type="button" disabled={disabled} onClick={() => open(view.mode === "rename" ? manage : undefined)}>{t("inbox.cancel")}</button>
            <button className="primary" disabled={disabled || !trimmed || view.mode === "rename" && trimmed === view.name}
              type="submit">{t("common.save")}</button>
          </footer>
        </form>}
        {view.mode === "delete" && <>
          <p className="topic-manager-name">{view.name}</p>
          <p className="topic-manager-help">{t("topics.deleteHelp")}</p>
          <footer>
            <button type="button" data-topic-focus disabled={disabled} onClick={() => open(manage)}>{t("inbox.cancel")}</button>
            <button type="button" className="danger-action" disabled={disabled}
              onClick={() => void apply({ action: "delete", name: view.name })}>{t("topics.delete")}</button>
          </footer>
        </>}
        {error && <p role="alert">{t(error)}</p>}
      </>}
    </dialog>
  </>;
}
