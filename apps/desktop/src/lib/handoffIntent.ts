export type HandoffIntent = { purpose: string; progress: string; nextStep: string };

export function composeHandoffRequest(instruction: string, intent: HandoffIntent, zh: boolean): string {
  const fields = [
    [zh ? "收集目的" : "Collection purpose", intent.purpose],
    [zh ? "当前进度" : "Current progress", intent.progress],
    [zh ? "后续计划" : "Planned next step", intent.nextStep],
  ].filter(([, value]) => value.trim());
  if (!fields.length) return instruction;
  const colon = zh ? "：" : ":";
  return [...fields.map(([label, value]) => `${label}${colon}\n${value.trim()}`), `${zh ? "这次希望 AI 协助" : "Help requested now"}${colon}\n${instruction.trim() || (zh ? "未指定具体任务。" : "No specific task specified.")}`].join("\n\n");
}
