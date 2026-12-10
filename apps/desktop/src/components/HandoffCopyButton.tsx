import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

export type CopyPhase = "copying" | "copied" | "error";

export default function HandoffCopyButton({
  label, phase, disabled, primary, onCopy, copiedMessage,
}: {
  label: string; phase?: CopyPhase; disabled: boolean; primary?: boolean; onCopy: () => void; copiedMessage?: string;
}) {
  const { t } = useTranslation();
  const feedbackId = useId();
  const controlRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const control = controlRef.current;
    if (!control || !phase) return;
    const row = control.parentElement;
    const message = control.querySelector<HTMLElement>(".handoff-copy-message");
    const button = control.querySelector("button");
    if (!row || !message || !button) return;
    const measure = () => {
      // The message may extend below neighboring buttons without sizing their row.
      const available = Math.max(0, row.getBoundingClientRect().right - control.getBoundingClientRect().left);
      control.style.setProperty("--copy-feedback-width", `${available}px`);
      control.style.setProperty("--copy-feedback-top", `${button.getBoundingClientRect().height + 6}px`);
      control.style.setProperty("--copy-feedback-space", `${message.getBoundingClientRect().height + 6}px`);
    };
    measure();
    const observer = new ResizeObserver(measure);
    [row, control, message].forEach(el => observer.observe(el));
    return () => {
      observer.disconnect();
      ["--copy-feedback-width", "--copy-feedback-top", "--copy-feedback-space"]
        .forEach(name => control.style.removeProperty(name));
    };
  }, [phase, t]);
  const [justCopied, setJustCopied] = useState(false);
  useEffect(() => {
    if (phase !== "copied") { setJustCopied(false); return; }
    setJustCopied(true);
    const timer = window.setTimeout(() => setJustCopied(false), 2500);
    return () => window.clearTimeout(timer);
  }, [phase]);
  const transientLabel = phase === "copying" ? t("batch.copying")
    : justCopied && phase === "copied" ? t("batch.copiedShort") : undefined;
  return <div ref={controlRef} className="handoff-copy-control" data-copy-phase={phase}>
    <button type="button" className={"handoff-copy-button" + (primary ? " primary" : "")}
      disabled={disabled} onClick={onCopy} aria-label={label}
      aria-describedby={phase ? feedbackId : undefined}>
      <span className={transientLabel ? "copy-original-label hidden-copy-label" : "copy-original-label"}>{label}</span>
      {transientLabel && <span className="copy-transient-label" aria-hidden="true">{transientLabel}</span>}
    </button>
    {phase && <p id={feedbackId} className="handoff-copy-message" data-copy-phase={phase}
      role={phase === "error" ? "alert" : "status"} aria-atomic="true">
      {phase === "copied" && copiedMessage ? copiedMessage : t(phase === "copying" ? "batch.copying" : phase === "copied" ? "batch.copied" : "batch.copyFailed")}
    </p>}
  </div>;
}
