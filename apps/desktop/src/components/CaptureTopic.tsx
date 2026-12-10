import { useEffect, useId, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useCaptureTopics } from "../lib/useCaptureTopics";

export type CaptureTopicChoice = { name: string; creating: boolean };

export function topicOptionValue(name: string) {
  return name ? "topic:" + name : "none";
}

export function topicOptionName(value: string) {
  return value.startsWith("topic:") ? value.slice(6) : "";
}

export function CaptureTopicOptions({ topics, manage = false }: { topics: string[]; manage?: boolean }) {
  const { t } = useTranslation();
  return <>
    <option value="none">{t("capture.noTopic")}</option>
    {topics.map(topic => <option key={topic} value={topicOptionValue(topic)}>{topic}</option>)}
    <option value="new">{t("capture.newTopic")}</option>
    {manage && <option value="manage">{t("topics.manage")}…</option>}
  </>;
}

type Props = {
  suggested: string;
  choice: CaptureTopicChoice | undefined;
  onChange: (choice: CaptureTopicChoice) => void;
  disabled: boolean;
};

export default function CaptureTopic({ suggested, choice, onChange, disabled }: Props) {
  const { t } = useTranslation();
  const id = useId();
  const nameInput = useRef<HTMLInputElement>(null);
  const { names, failed, reload } = useCaptureTopics();

  useEffect(() => {
    if (choice?.creating) nameInput.current?.focus();
  }, [choice?.creating]);

  const suggestion = !names || names.includes(suggested) ? suggested : "";
  const name = choice?.name ?? suggestion;
  const topics = [...new Set([suggestion, ...(names ?? [])])].filter(Boolean);
  const selected = choice?.creating ? "new" : topicOptionValue(name);
  const unavailable = !!name && !choice?.creating && !!names && !names.includes(name);

  return <section className="capture-topic">
    <label htmlFor={id}>{t("capture.topicLabel")}</label>
    <select id={id} value={selected} disabled={disabled} onKeyDown={event => {
      if (event.key === "Enter" || event.key === "Escape") event.stopPropagation();
    }} onChange={event => {
      const value = event.target.value;
      onChange({ name: topicOptionName(value), creating: value === "new" });
    }}>
      {unavailable && <option value={selected} disabled>{t("topics.removedOption", { name })}</option>}
      <CaptureTopicOptions topics={topics} />
    </select>
    {choice?.creating && <label className="capture-topic-new">
      <span>{t("capture.topicName")}</span>
      <input ref={nameInput} maxLength={120} value={choice.name} disabled={disabled}
        onChange={event => onChange({ name: event.target.value, creating: true })} />
    </label>}
    {failed && <div role="status" className="capture-topic-error">
      {t("capture.topicsUnavailable")} <button type="button" disabled={disabled} onClick={reload}>{t("common.retry")}</button>
    </div>}
  </section>;
}
