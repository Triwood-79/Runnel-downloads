import type { ReactNode } from "react";

export default function SettingsSection({ title, children, className = "" }: { title: string; children: ReactNode; className?: string }) {
  return <details className={`settings-panel settings-section ${className}`}>
    <summary><h2>{title}</h2><svg className="settings-chevron" width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true"><path d="m7 4 6 6-6 6"/></svg></summary>
    <div className="settings-section-body">{children}</div>
  </details>;
}
