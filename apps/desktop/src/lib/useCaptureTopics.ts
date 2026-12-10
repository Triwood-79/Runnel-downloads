import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export function useCaptureTopics() {
  const [names, setNames] = useState<string[]>();
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let active = true;
    let request = 0;
    let unlisten: (() => void) | undefined;
    const load = () => {
      const id = ++request;
      void invoke<string[]>("list_capture_topics").then(result => {
        if (!active || id !== request) return;
        setNames(result);
        setFailed(false);
      }, () => {
        if (active && id === request) setFailed(true);
      });
    };
    load();
    void listen("items-changed", load).then(dispose => {
      if (active) unlisten = dispose;
      else dispose();
    });
    return () => { active = false; unlisten?.(); };
  }, [attempt]);

  return { names, failed, reload: () => setAttempt(previous => previous + 1) };
}
